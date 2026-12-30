use crate::annotations::{AnnotationItem, PenKind, ShapeKind, StampKind, TapeStyle};
use crate::audio::{self, AudioEngine, VoiceRecorder};
use crate::dialogs::{
    self, AuditDialogState, BatchDialogState, CitationDialogState, ColorLegendDialogState,
    CompressDialogState, CropDialogState, DialogAction, ExportDialogState, FolderSearchHit,
    FolderSearchState, HeaderFooterDialogState, MergeDialogState, NUpDialogState,
    NotebookDialogState, OcrDialogState, QrDialogState, SecurityDialogState, SignatureStudioState,
    SplitExtractDialogState, StudyDockState, StudyDockTab, TranslatorPanelState, UpdateDialogState,
    VisualDiffState, VoiceDialogState, WatermarkDialogState, WorkspaceDialogState,
};
use crate::documents;
use crate::icons::{self, Icon};
use crate::ipc;
use crate::pdf_engine::{
    CharBox, DocMetadata, DocStats, FormFieldInfo, LinkTarget, OutlineItem, PageLink, PageSizePt,
    PdfEngineHandle, SearchHit, TextBlockInfo, WorkerCmd, WorkerEvent,
};
use crate::presentation;
use crate::print_win;
use crate::state::{
    AppConfig, NamedWorkspace, PaperTheme, SavedSignatureKind, ThemeMode, ViewMode, ZoomMode,
};
use crate::student::{self, DictRequest, DictionaryHandle, Flashcard, StudyScratchpad};
use crate::theme::{apply_theme, install_system_unicode_fonts};
use crate::translator::{TranslateRequest, TranslatorHandle};
use crate::updater::{self, UpdateEngine};
use crate::v4_tools;
use egui::{
    Align, Color32, ColorImage, CornerRadius, CursorIcon, FontId, Frame, Key, Layout, Margin,
    Modifiers, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, TextureHandle, TextureOptions,
    Vec2,
};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

const MAX_PAGE_TEXTURES: usize = 10;
const MAX_THUMB_TEXTURES: usize = 48;
const PAGE_GAP_PT: f32 = 18.0;
const THUMB_WIDTH_PX: u32 = 176;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarTab {
    Thumbnails,
    Outline,
    Bookmarks,
    Notes,
    Search,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MeasureUnit {
    Inches,
    Mm,
    Cm,
    Feet,
}

impl MeasureUnit {
    fn label(self) -> &'static str {
        match self {
            MeasureUnit::Inches => "in",
            MeasureUnit::Mm => "mm",
            MeasureUnit::Cm => "cm",
            MeasureUnit::Feet => "ft",
        }
    }

    fn from_points(self, pts: f32) -> f32 {
        let inches = pts / 72.0;
        match self {
            MeasureUnit::Inches => inches,
            MeasureUnit::Mm => inches * 25.4,
            MeasureUnit::Cm => inches * 2.54,
            MeasureUnit::Feet => inches / 12.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum ActiveTool {
    Select,
    Hand,
    EditText,
    Highlight,
    Underline,
    Strikeout,
    Ink,
    TextBox,
    StickyNote,
    Shape(ShapeKind),
    PlaceStamp(StampKind),
    PlaceQr {
        data: String,
        side: usize,
        modules: Vec<bool>,
    },
    PlaceImage {
        png_bytes: Vec<u8>,
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    },
    TableExtract,
    Measure,
    StudyTape,
    VoiceNote,
    Redact,
    Snapshot,
}

struct PendingVoiceNote {
    page_index: usize,
    pos: [f32; 2],
    label: String,
}

#[derive(Debug, Clone, Copy)]
enum AnnotDragMode {
    Move { idx: usize, last_norm: [f32; 2] },
    Resize { idx: usize },
}

struct CachedTexture {
    handle: TextureHandle,
    rendered_width_px: u32,
    rotation_steps: u8,
    paper_theme: PaperTheme,
    last_used: u64,
}

struct PageInteractiveData {
    chars: Vec<CharBox>,
    links: Vec<PageLink>,
    text_blocks: Vec<TextBlockInfo>,
}

struct PendingTextEdit {
    page_index: usize,
    obj_index: usize,
    text: String,
    font_size: f32,
    color: [u8; 4],
    bold: bool,
}

struct TextSelection {
    page_index: usize,
    anchor_char: usize,
    focus_char: usize,
}

struct PendingTextPlacement {
    page_index: usize,
    pos: [f32; 2],
    is_sticky_note: bool,
    input: String,
}

struct DocumentTab {
    id: u64,
    path: PathBuf,
    title: String,
    loading: bool,
    error: Option<String>,
    pages: Vec<PageSizePt>,
    outline: Vec<OutlineItem>,
    metadata: DocMetadata,
    form_fields: Vec<FormFieldInfo>,
    slide_notes: Vec<String>,
    is_presentation: bool,
    stats: Option<DocStats>,
    file_size: u64,
    dirty: bool,

    // View state
    current_page: usize,
    page_input: String,
    zoom_mode: ZoomMode,
    zoom: f32,
    rotation_steps: u8,
    pending_scroll_to_page: Option<usize>,
    scroll_offset_x: f32,
    scroll_offset_y: f32,

    // Split-screen compare state
    split_enabled: bool,
    split_page: usize,

    // Page organizer grid view
    organizer_mode: bool,

    // Caches (strictly bounded for low RAM)
    page_cache: HashMap<usize, CachedTexture>,
    thumb_cache: HashMap<usize, CachedTexture>,
    in_flight_pages: HashMap<usize, (u32, u8, PaperTheme)>,
    in_flight_thumbs: HashSet<usize>,
    page_data: HashMap<usize, PageInteractiveData>,
    requested_page_data: HashSet<usize>,
    lru_clock: u64,

    // Annotations (unsaved overlays committed on Ctrl+S / Save As)
    annotations: Vec<AnnotationItem>,
    redo_stack: Vec<AnnotationItem>,
    selected_annot: Option<usize>,
    annot_drag: Option<AnnotDragMode>,

    // Interactive drawing / selection state
    selection: Option<TextSelection>,
    active_ink: Option<(usize, Vec<[f32; 2]>)>,
    active_drag_rect: Option<(usize, [f32; 2], [f32; 2])>,
    pending_text_box: Option<PendingTextPlacement>,
    pending_text_edit: Option<PendingTextEdit>,

    // Search state
    search_open: bool,
    search_query: String,
    search_case_sensitive: bool,
    search_regex: bool,
    search_id: u64,
    searching: bool,
    search_hits: Vec<SearchHit>,
    active_hit: usize,
    focus_search_input: bool,

    // v4.0 / v5.0 multi-select pages, citations, auto-reload & crash-safe autosave
    selected_pages: HashSet<usize>,
    last_select_anchor: Option<usize>,
    last_file_mtime: Option<SystemTime>,
    last_mtime_check: Instant,
    references: HashMap<u32, String>,
    last_autosave_count: usize,
    last_autosave_at: Instant,
}

impl DocumentTab {
    fn new(id: u64, path: PathBuf, initial_page: usize) -> Self {
        let title = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Document.pdf")
            .to_string();
        Self {
            id,
            path,
            title,
            loading: true,
            error: None,
            pages: Vec::new(),
            outline: Vec::new(),
            metadata: DocMetadata::default(),
            form_fields: Vec::new(),
            slide_notes: Vec::new(),
            is_presentation: false,
            stats: None,
            file_size: 0,
            dirty: false,
            current_page: initial_page,
            page_input: (initial_page + 1).to_string(),
            zoom_mode: ZoomMode::FitWidth,
            zoom: 1.0,
            rotation_steps: 0,
            pending_scroll_to_page: if initial_page > 0 {
                Some(initial_page)
            } else {
                None
            },
            scroll_offset_x: 0.0,
            scroll_offset_y: 0.0,
            split_enabled: false,
            split_page: 0,
            organizer_mode: false,
            page_cache: HashMap::new(),
            thumb_cache: HashMap::new(),
            in_flight_pages: HashMap::new(),
            in_flight_thumbs: HashSet::new(),
            page_data: HashMap::new(),
            requested_page_data: HashSet::new(),
            lru_clock: 0,
            annotations: Vec::new(),
            redo_stack: Vec::new(),
            selected_annot: None,
            annot_drag: None,
            selection: None,
            active_ink: None,
            active_drag_rect: None,
            pending_text_box: None,
            pending_text_edit: None,
            search_open: false,
            search_query: String::new(),
            search_case_sensitive: false,
            search_regex: false,
            search_id: 0,
            searching: false,
            search_hits: Vec::new(),
            active_hit: 0,
            focus_search_input: false,
            selected_pages: HashSet::new(),
            last_select_anchor: None,
            last_file_mtime: None,
            last_mtime_check: Instant::now(),
            references: HashMap::new(),
            last_autosave_count: 0,
            last_autosave_at: Instant::now(),
        }
    }

    fn rotated_size_pt(&self, page_index: usize) -> Vec2 {
        let p = self.pages.get(page_index).copied().unwrap_or(PageSizePt {
            width: 612.0,
            height: 792.0,
        });
        if self.rotation_steps % 2 == 1 {
            Vec2::new(p.height, p.width)
        } else {
            Vec2::new(p.width, p.height)
        }
    }

    fn effective_zoom(&self, avail: Vec2, view_mode: ViewMode) -> f32 {
        let cur = self.rotated_size_pt(self.current_page);
        let base_w = cur.x * (96.0 / 72.0);
        let base_h = cur.y * (96.0 / 72.0);
        let spread_mult = match view_mode {
            ViewMode::BookSpread | ViewMode::BookSpreadCover => 2.04,
            _ => 1.0,
        };
        match self.zoom_mode {
            ZoomMode::FitWidth => {
                ((avail.x - 48.0).max(160.0) / (base_w * spread_mult).max(1.0)).clamp(0.2, 5.0)
            }
            ZoomMode::FitPage => {
                let zw = (avail.x - 48.0).max(160.0) / (base_w * spread_mult).max(1.0);
                let zh = (avail.y - 36.0).max(160.0) / base_h.max(1.0);
                zw.min(zh).clamp(0.2, 5.0)
            }
            ZoomMode::Custom => self.zoom.clamp(0.2, 5.0),
        }
    }

    fn page_display_size(&self, page_index: usize, zoom: f32) -> Vec2 {
        let pt = self.rotated_size_pt(page_index);
        let px_per_pt = (96.0 / 72.0) * zoom;
        Vec2::new((pt.x * px_per_pt).max(40.0), (pt.y * px_per_pt).max(40.0))
    }

    fn jump_to_page(&mut self, page_index: usize) {
        if self.pages.is_empty() {
            return;
        }
        let clamped = page_index.min(self.pages.len() - 1);
        self.current_page = clamped;
        self.page_input = (clamped + 1).to_string();
        self.pending_scroll_to_page = Some(clamped);
    }

    fn evict_caches(&mut self) {
        while self.page_cache.len() > MAX_PAGE_TEXTURES {
            if let Some((&oldest_key, _)) = self.page_cache.iter().min_by_key(|(_, v)| v.last_used)
            {
                self.page_cache.remove(&oldest_key);
            } else {
                break;
            }
        }
        while self.thumb_cache.len() > MAX_THUMB_TEXTURES {
            if let Some((&oldest_key, _)) =
                self.thumb_cache.iter().min_by_key(|(_, v)| v.last_used)
            {
                self.thumb_cache.remove(&oldest_key);
            } else {
                break;
            }
        }
    }

    fn clear_all_caches(&mut self) {
        self.page_cache.clear();
        self.thumb_cache.clear();
        self.in_flight_pages.clear();
        self.in_flight_thumbs.clear();
        self.page_data.clear();
        self.requested_page_data.clear();
        self.selection = None;
    }

    fn invalidate_renders(&mut self) {
        self.in_flight_pages.clear();
    }

    fn selected_text_and_rects(&self) -> Option<(usize, String, Vec<[f32; 4]>)> {
        let sel = self.selection.as_ref()?;
        let data = self.page_data.get(&sel.page_index)?;
        if data.chars.is_empty() {
            return None;
        }
        let a = sel.anchor_char.min(sel.focus_char).min(data.chars.len() - 1);
        let b = sel.anchor_char.max(sel.focus_char).min(data.chars.len() - 1);
        let mut text = String::new();
        let mut line_rects: Vec<[f32; 4]> = Vec::new();
        let mut prev_box: Option<[f32; 4]> = None;
        for c in &data.chars[a..=b] {
            if c.ch.is_whitespace() {
                if !text.ends_with(' ') && !text.is_empty() {
                    text.push(' ');
                }
                continue;
            }
            // Insert space if PDF jumped to a new line or left a word-gap without an explicit space char
            if let Some(pb) = prev_box {
                let avg_h = ((pb[3] - pb[1]).abs() + (c.rect[3] - c.rect[1]).abs()) * 0.5;
                let line_jump = (c.rect[1] - pb[1]).abs() > avg_h.max(0.01) * 0.65;
                let word_gap = c.rect[0] - pb[2] > avg_h.max(0.008) * 0.28;
                if (line_jump || word_gap) && !text.ends_with(' ') && !text.ends_with('-') {
                    text.push(' ');
                } else if line_jump && text.ends_with('-') {
                    text.pop(); // De-hyphenate wrapped PDF word!
                }
            }
            text.push(c.ch);
            prev_box = Some(c.rect);

            // Merge adjacent characters on the same horizontal line into clean highlight rects
            if let Some(last) = line_rects.last_mut() {
                let same_line = (c.rect[1] - last[1]).abs() < 0.018
                    && (c.rect[3] - last[3]).abs() < 0.018
                    && c.rect[0] >= last[0] - 0.01
                    && c.rect[0] <= last[2] + 0.03;
                if same_line {
                    last[0] = last[0].min(c.rect[0]);
                    last[1] = last[1].min(c.rect[1]);
                    last[2] = last[2].max(c.rect[2]);
                    last[3] = last[3].max(c.rect[3]);
                    continue;
                }
            }
            line_rects.push(c.rect);
        }
        if line_rects.is_empty() {
            return None;
        }
        Some((sel.page_index, text, line_rects))
    }
}

struct PasswordPrompt {
    doc_id: u64,
    path: PathBuf,
    input: String,
    wrong_password: bool,
}

struct Toast {
    message: String,
    expires: Instant,
}

pub struct RustPdfApp {
    engine: PdfEngineHandle,
    translator: TranslatorHandle,
    dictionary: DictionaryHandle,
    ipc_rx: std::sync::mpsc::Receiver<Vec<PathBuf>>,
    audio: AudioEngine,
    voice_recorder: VoiceRecorder,
    updater: UpdateEngine,
    engine_error: Option<String>,
    config: AppConfig,
    tabs: Vec<DocumentTab>,
    active_tab: usize,
    next_doc_id: u64,
    next_card_id: u64,

    // UI state
    sidebar_tab: SidebarTab,
    annotate_dock_open: bool,
    active_tool: ActiveTool,
    pen_kind: PenKind,
    tape_style: TapeStyle,
    pen_opacity: f32,
    annot_color: [u8; 4],
    annot_stroke_width: f32,
    pending_voice_note: Option<PendingVoiceNote>,
    auto_scroll: bool,
    auto_scroll_speed: f32,
    middle_autoscroll_anchor: Option<Pos2>,
    middle_press_start: Option<Pos2>,
    middle_dragging: bool,
    new_bookmark_label: String,
    notes_color_filter: Option<String>,
    study_minute_tick: Instant,
    last_observed_page: Option<(u64, usize)>,

    // v4.0 / v5.0 Reading & Power modes
    zen_mode: bool,
    command_palette_open: bool,
    command_palette_query: String,
    focus_cmd_input: bool,
    focus_ruler: bool,
    reflow_mode: bool,
    reflow_font_size: f32,
    reflow_text_cache: HashMap<(u64, usize), String>,
    reflow_in_flight: HashSet<(u64, usize)>,
    pinned_portal: Option<(u64, usize)>,
    pomodoro_end: Option<Instant>,
    pomodoro_running: bool,
    measure_unit: MeasureUnit,
    measure_scale: f32,
    active_measure: Option<(usize, [f32; 2], [f32; 2])>,
    image_textures: HashMap<u64, TextureHandle>,

    // Dialogs & Docks
    show_info_modal: bool,
    show_forms_modal: bool,
    sig_studio: SignatureStudioState,
    merge_dialog: MergeDialogState,
    split_dialog: SplitExtractDialogState,
    export_dialog: ExportDialogState,
    watermark_dialog: WatermarkDialogState,
    ocr_dialog: OcrDialogState,
    compress_dialog: CompressDialogState,
    crop_dialog: CropDialogState,
    header_footer_dialog: HeaderFooterDialogState,
    security_dialog: SecurityDialogState,
    translator_panel: TranslatorPanelState,
    study_dock: StudyDockState,
    citation_dialog: CitationDialogState,
    folder_search_dialog: FolderSearchState,
    legend_dialog: ColorLegendDialogState,
    voice_dialog: VoiceDialogState,
    update_dialog: UpdateDialogState,
    notebook_dialog: NotebookDialogState,
    nup_dialog: NUpDialogState,
    qr_dialog: QrDialogState,
    diff_dialog: VisualDiffState,
    batch_dialog: BatchDialogState,
    audit_dialog: AuditDialogState,
    workspace_dialog: WorkspaceDialogState,
    password_prompt: Option<PasswordPrompt>,

    toast: Option<Toast>,
    is_fullscreen: bool,
    slideshow_mode: bool,
    slideshow_laser: bool,
    slideshow_pen: bool,
    slideshow_notes: bool,
    laser_trail: VecDeque<(Pos2, Instant)>,
    last_viewport_size: Vec2,
    pending_open_queue: VecDeque<PathBuf>,
}

impl RustPdfApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_files: Vec<PathBuf>) -> Self {
        let mut config = AppConfig::load();
        let today = current_date_string();
        if config.last_study_date != today {
            config.last_study_date = today;
            config.study_minutes_today = 0;
            config.pages_read_today = 0;
        }
        let next_card_id = config
            .flashcards
            .iter()
            .map(|c| c.id)
            .max()
            .unwrap_or(0)
            + 1;
        install_system_unicode_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx, config.theme);

        let engine = PdfEngineHandle::spawn(cc.egui_ctx.clone());
        let translator = TranslatorHandle::spawn(cc.egui_ctx.clone());
        let dictionary = DictionaryHandle::spawn(cc.egui_ctx.clone());
        let audio = AudioEngine::new(cc.egui_ctx.clone());
        let updater = UpdateEngine::new(cc.egui_ctx.clone());
        let ipc_rx = ipc::start_ipc_listener(cc.egui_ctx.clone());

        let init_acc = config.theme.palette().accent;
        let mut app = Self {
            engine,
            translator,
            dictionary,
            ipc_rx,
            audio,
            voice_recorder: VoiceRecorder::new(),
            updater,
            engine_error: None,
            config,
            tabs: Vec::new(),
            active_tab: 0,
            next_doc_id: 1,
            next_card_id,
            sidebar_tab: SidebarTab::Thumbnails,
            annotate_dock_open: false,
            active_tool: ActiveTool::Select,
            pen_kind: PenKind::Ballpoint,
            tape_style: TapeStyle::Classic,
            pen_opacity: 1.0,
            annot_color: [init_acc.r(), init_acc.g(), init_acc.b(), 255],
            annot_stroke_width: 2.5,
            pending_voice_note: None,
            auto_scroll: false,
            auto_scroll_speed: 45.0,
            middle_autoscroll_anchor: None,
            middle_press_start: None,
            middle_dragging: false,
            new_bookmark_label: String::new(),
            notes_color_filter: None,
            study_minute_tick: Instant::now(),
            last_observed_page: None,
            zen_mode: false,
            command_palette_open: false,
            command_palette_query: String::new(),
            focus_cmd_input: false,
            focus_ruler: false,
            reflow_mode: false,
            reflow_font_size: 16.0,
            reflow_text_cache: HashMap::new(),
            reflow_in_flight: HashSet::new(),
            pinned_portal: None,
            pomodoro_end: None,
            pomodoro_running: false,
            measure_unit: MeasureUnit::Inches,
            measure_scale: 1.0,
            active_measure: None,
            image_textures: HashMap::new(),
            show_info_modal: false,
            show_forms_modal: false,
            sig_studio: SignatureStudioState::new(),
            merge_dialog: MergeDialogState::default(),
            split_dialog: SplitExtractDialogState::default(),
            export_dialog: ExportDialogState::default(),
            watermark_dialog: WatermarkDialogState::default(),
            ocr_dialog: OcrDialogState::default(),
            compress_dialog: CompressDialogState::default(),
            crop_dialog: CropDialogState::default(),
            header_footer_dialog: HeaderFooterDialogState::default(),
            security_dialog: SecurityDialogState::default(),
            translator_panel: TranslatorPanelState::default(),
            study_dock: StudyDockState::default(),
            citation_dialog: CitationDialogState::default(),
            folder_search_dialog: FolderSearchState::default(),
            legend_dialog: ColorLegendDialogState::default(),
            voice_dialog: VoiceDialogState::default(),
            update_dialog: UpdateDialogState::default(),
            notebook_dialog: NotebookDialogState::default(),
            nup_dialog: NUpDialogState::default(),
            qr_dialog: QrDialogState::default(),
            diff_dialog: VisualDiffState::default(),
            batch_dialog: BatchDialogState::default(),
            audit_dialog: AuditDialogState::default(),
            workspace_dialog: WorkspaceDialogState::default(),
            password_prompt: None,
            toast: None,
            is_fullscreen: false,
            slideshow_mode: false,
            slideshow_laser: false,
            slideshow_pen: false,
            slideshow_notes: false,
            laser_trail: VecDeque::new(),
            last_viewport_size: Vec2::new(900.0, 700.0),
            pending_open_queue: initial_files.into(),
        };

        let had_cli_files = !app.pending_open_queue.is_empty();
        while let Some(path) = app.pending_open_queue.pop_front() {
            app.open_path(path);
        }

        // Session restore: reopen last open tabs if enabled and launched cleanly
        if !had_cli_files && app.config.restore_session {
            let restore_list = app.config.last_open_files.clone();
            for p in restore_list {
                if p.exists() {
                    app.open_path(p);
                }
            }
        }

        // Non-blocking startup update check (silent if repo is not configured yet)
        if app.config.update_auto_check {
            app.updater.check_for_updates(
                &app.config.update_github_repo,
                app.config.update_include_prereleases,
                true,
            );
        }

        app
    }

    fn toggle_slideshow(&mut self, ctx: &egui::Context) {
        if self.slideshow_mode {
            self.exit_slideshow(ctx);
        } else {
            self.slideshow_mode = true;
            self.is_fullscreen = true;
            self.slideshow_laser = false;
            self.slideshow_pen = false;
            self.laser_trail.clear();
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
    }

    fn exit_slideshow(&mut self, ctx: &egui::Context) {
        self.slideshow_mode = false;
        self.is_fullscreen = false;
        self.slideshow_laser = false;
        self.slideshow_pen = false;
        self.laser_trail.clear();
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    }

    fn render_slideshow_stage(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let paper_theme = self.config.paper_theme;
        let ppp = ctx.pixels_per_point();
        let pal = self.config.theme.palette();

        // Optional bottom Speaker Notes drawer
        if self.slideshow_notes {
            let note_text = self
                .tabs
                .get(self.active_tab)
                .and_then(|t| t.slide_notes.get(t.current_page))
                .cloned()
                .unwrap_or_default();
            egui::Panel::bottom("slideshow_notes")
                .exact_size(110.0)
                .frame(
                    Frame::new()
                        .fill(Color32::from_rgb(18, 20, 26))
                        .stroke(Stroke::new(1.0, pal.border))
                        .inner_margin(Margin::symmetric(20, 10)),
                )
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Speaker Notes")
                            .size(12.0)
                            .strong()
                            .color(pal.accent_soft),
                    );
                    ScrollArea::vertical().show(ui, |ui| {
                        let txt = if note_text.trim().is_empty() {
                            "No speaker notes on this slide."
                        } else {
                            note_text.trim()
                        };
                        ui.label(RichText::new(txt).size(13.5).color(Color32::from_rgb(235, 236, 240)));
                    });
                });
        }

        // Bottom Presenter HUD bar
        let mut exit_req = false;
        egui::Panel::bottom("slideshow_hud")
            .exact_size(46.0)
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(12, 13, 17))
                    .inner_margin(Margin::symmetric(16, 8)),
            )
            .show(ui, |ui| {
                let tab = &mut self.tabs[self.active_tab];
                let count = tab.pages.len();
                ui.horizontal_centered(|ui| {
                    if ui
                        .add_enabled(tab.current_page > 0, toolbar_icon_btn("<"))
                        .clicked()
                    {
                        tab.jump_to_page(tab.current_page - 1);
                    }
                    ui.label(
                        RichText::new(format!("Slide {} / {}", tab.current_page + 1, count))
                            .size(13.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    if ui
                        .add_enabled(tab.current_page + 1 < count, toolbar_icon_btn(">"))
                        .clicked()
                    {
                        tab.jump_to_page(tab.current_page + 1);
                    }
                    ui.separator();
                    if toolbar_btn(ui, "Laser (L)", self.slideshow_laser).clicked() {
                        self.slideshow_laser = !self.slideshow_laser;
                        if self.slideshow_laser {
                            self.slideshow_pen = false;
                        }
                    }
                    if toolbar_btn(ui, "Pen (P)", self.slideshow_pen).clicked() {
                        self.slideshow_pen = !self.slideshow_pen;
                        if self.slideshow_pen {
                            self.slideshow_laser = false;
                        }
                    }
                    if toolbar_btn(ui, "Notes (N)", self.slideshow_notes).clicked() {
                        self.slideshow_notes = !self.slideshow_notes;
                    }
                    if !tab.annotations.is_empty() && ui.button("Undo Ink").clicked() {
                        tab.annotations.pop();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Exit Slideshow (Esc)")
                                        .size(12.2)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(pal.accent)
                                .corner_radius(CornerRadius::same(6)),
                            )
                            .clicked()
                        {
                            exit_req = true;
                        }
                    });
                });
            });

        // Main black presentation stage
        egui::CentralPanel::default()
            .frame(Frame::new().fill(Color32::from_rgb(8, 9, 12)).inner_margin(Margin::same(14)))
            .show(ui, |ui| {
                let avail = ui.available_size();
                let tab = &mut self.tabs[self.active_tab];
                if tab.pages.is_empty() {
                    return;
                }
                let p = tab.current_page.min(tab.pages.len() - 1);
                let pt = tab.rotated_size_pt(p);
                let scale = ((avail.x - 12.0).max(100.0) / pt.x.max(1.0))
                    .min((avail.y - 12.0).max(100.0) / pt.y.max(1.0));
                let sz = Vec2::new((pt.x * scale).max(60.0), (pt.y * scale).max(60.0));
                let (stage_rect, _) = ui.allocate_exact_size(avail, Sense::hover());
                let slide_rect = Rect::from_center_size(stage_rect.center(), sz);

                let desired_px = ((slide_rect.width() * ppp).round() as u32).clamp(256, 3840);
                let bucket_px = ((desired_px + 31) / 32) * 32;
                let needs_render = match tab.page_cache.get(&p) {
                    Some(c) => {
                        c.rotation_steps != tab.rotation_steps
                            || c.paper_theme != paper_theme
                            || (c.rendered_width_px as i32 - bucket_px as i32).abs() > 64
                    }
                    None => true,
                };
                if needs_render
                    && tab.in_flight_pages.get(&p)
                        != Some(&(bucket_px, tab.rotation_steps, paper_theme))
                {
                    tab.in_flight_pages
                        .insert(p, (bucket_px, tab.rotation_steps, paper_theme));
                    let _ = self.engine.tx.send(WorkerCmd::RenderPage {
                        doc_id: tab.id,
                        page_index: p,
                        width_px: bucket_px,
                        rotation_steps: tab.rotation_steps,
                        paper_theme,
                        is_thumbnail: false,
                    });
                }

                let painter = ui.painter();
                painter.rect_filled(
                    slide_rect,
                    CornerRadius::same(4),
                    paper_placeholder_color(paper_theme),
                );
                if let Some(cached) = tab.page_cache.get_mut(&p) {
                    tab.lru_clock += 1;
                    cached.last_used = tab.lru_clock;
                    painter.image(
                        cached.handle.id(),
                        slide_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                draw_page_annotations(
                    painter,
                    &tab.annotations,
                    p,
                    tab.rotation_steps,
                    slide_rect,
                    None,
                    pal.accent,
                    &self.image_textures,
                    None,
                );

                let resp = ui.interact(
                    slide_rect,
                    ui.scope_id().with(("slide_stage", tab.id, p)),
                    Sense::click_and_drag(),
                );

                if self.slideshow_pen {
                    ctx.set_cursor_icon(CursorIcon::Crosshair);
                    if resp.drag_started() {
                        if let Some(pos) = resp.interact_pointer_pos() {
                            let norm = screen_to_unrotated_norm(pos, slide_rect, tab.rotation_steps);
                            tab.active_ink = Some((p, vec![norm]));
                        }
                    } else if resp.dragged() {
                        if let (Some(pos), Some((ip, pts))) =
                            (resp.interact_pointer_pos(), tab.active_ink.as_mut())
                        {
                            if *ip == p {
                                pts.push(screen_to_unrotated_norm(
                                    pos,
                                    slide_rect,
                                    tab.rotation_steps,
                                ));
                            }
                        }
                    } else if resp.drag_stopped() {
                        if let Some((ip, pts)) = tab.active_ink.take() {
                            if pts.len() >= 2 {
                                tab.annotations.push(AnnotationItem::Ink {
                                    page_index: ip,
                                    strokes: vec![pts],
                                    color: [239, 68, 68, 255],
                                    width_pt: 3.0,
                                    pen_kind: PenKind::Ballpoint,
                                });
                            }
                        }
                    }
                    if let Some((ip, pts)) = &tab.active_ink {
                        if *ip == p && pts.len() >= 2 {
                            let sp: Vec<Pos2> = pts
                                .iter()
                                .map(|&pt| map_normalized_point(pt, tab.rotation_steps, slide_rect))
                                .collect();
                            painter.add(egui::Shape::line(
                                sp,
                                Stroke::new(3.0, Color32::from_rgb(239, 68, 68)),
                            ));
                        }
                    }
                } else if self.slideshow_laser {
                    ctx.set_cursor_icon(CursorIcon::None);
                    let now = Instant::now();
                    if let Some(pos) = resp.hover_pos() {
                        self.laser_trail.push_back((pos, now));
                        ctx.request_repaint();
                    }
                    while let Some(&(_, t)) = self.laser_trail.front() {
                        if now.duration_since(t) > Duration::from_millis(260) {
                            self.laser_trail.pop_front();
                        } else {
                            break;
                        }
                    }
                    let trail: Vec<(Pos2, f32)> = self
                        .laser_trail
                        .iter()
                        .map(|&(pos, t)| {
                            let age = now.duration_since(t).as_secs_f32() / 0.26;
                            (pos, (1.0 - age).clamp(0.0, 1.0))
                        })
                        .collect();
                    for w in trail.windows(2) {
                        let a = (w[1].1 * 170.0) as u8;
                        painter.line_segment(
                            [w[0].0, w[1].0],
                            Stroke::new(3.5 * w[1].1, Color32::from_rgba_unmultiplied(255, 40, 40, a)),
                        );
                    }
                    if let Some(&(tip, _)) = trail.last() {
                        painter.circle_filled(
                            tip,
                            13.0,
                            Color32::from_rgba_unmultiplied(255, 30, 30, 55),
                        );
                        painter.circle_filled(
                            tip,
                            6.0,
                            Color32::from_rgba_unmultiplied(255, 45, 45, 220),
                        );
                        painter.circle_filled(tip, 2.5, Color32::WHITE);
                    }
                } else if resp.clicked() && p + 1 < tab.pages.len() {
                    tab.jump_to_page(p + 1);
                }
            });

        if exit_req {
            self.exit_slideshow(ctx);
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some(Toast {
            message: msg.into(),
            expires: Instant::now() + Duration::from_secs(3),
        });
    }

    fn request_translation(&mut self, text: String) {
        let clean = text.trim().to_string();
        self.study_dock.open = true;
        self.study_dock.tab = StudyDockTab::Translate;
        self.translator_panel.open = true;
        self.translator_panel.source_text = clean.clone();
        self.translator_panel.error = None;
        if clean.is_empty() {
            self.translator_panel.loading = false;
            return;
        }
        self.translator_panel.loading = true;
        self.translator_panel.req_id = self.translator_panel.req_id.wrapping_add(1);
        let _ = self.translator.tx.send(TranslateRequest {
            req_id: self.translator_panel.req_id,
            source_text: clean,
            config: self.config.translator.clone(),
        });
    }

    fn request_definition(&mut self, term: String) {
        let clean = term.trim().to_string();
        self.study_dock.open = true;
        self.study_dock.tab = StudyDockTab::Dictionary;
        self.study_dock.dict_query = clean.clone();
        self.study_dock.dict_error = None;
        if clean.is_empty() {
            self.study_dock.dict_loading = false;
            return;
        }
        self.study_dock.dict_loading = true;
        self.study_dock.dict_req_id = self.study_dock.dict_req_id.wrapping_add(1);
        let _ = self.dictionary.tx.send(DictRequest {
            req_id: self.study_dock.dict_req_id,
            term: clean,
        });
    }

    fn poll_dictionary_events(&mut self) {
        while let Ok(resp) = self.dictionary.rx.try_recv() {
            if resp.req_id != self.study_dock.dict_req_id {
                continue;
            }
            self.study_dock.dict_loading = false;
            match resp.body {
                Ok(text) => {
                    self.study_dock.dict_title = resp.title;
                    self.study_dock.dict_source = resp.source;
                    self.study_dock.dict_body = text;
                    self.study_dock.dict_error = None;
                }
                Err(e) => {
                    self.study_dock.dict_error = Some(e);
                }
            }
        }
    }

    fn open_citation_dialog(&mut self) {
        if let Some(tab) = self.tabs.get(self.active_tab) {
            self.citation_dialog.title = tab
                .metadata
                .title
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    tab.path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&tab.title)
                        .to_string()
                });
            self.citation_dialog.author = tab.metadata.author.clone().unwrap_or_default();
            self.citation_dialog.publisher = tab.metadata.producer.clone().unwrap_or_default();
        }
        self.citation_dialog.open = true;
    }

    fn poll_autosave_and_stats(&mut self) {
        // Count unique page turns toward today's reading stats
        if let Some(tab) = self.tabs.get(self.active_tab) {
            if !tab.pages.is_empty() {
                let cur = (tab.id, tab.current_page);
                if self.last_observed_page != Some(cur) {
                    if let Some((prev_id, _)) = self.last_observed_page {
                        if prev_id == tab.id {
                            self.config.pages_read_today =
                                self.config.pages_read_today.saturating_add(1);
                        }
                    }
                    self.last_observed_page = Some(cur);
                }
            }
        }

        // Track active study minutes cleanly (once per 60s when a document is open)
        if !self.tabs.is_empty() && self.study_minute_tick.elapsed() >= Duration::from_secs(60) {
            self.study_minute_tick = Instant::now();
            self.config.study_minutes_today = self.config.study_minutes_today.saturating_add(1);
            self.config.save();
        }

        // Crash-safe debounced autosave for unsaved annotations & study tapes
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            let cur_cnt = tab.annotations.len();
            if cur_cnt != tab.last_autosave_count
                && tab.last_autosave_at.elapsed() >= Duration::from_secs(3)
            {
                tab.last_autosave_count = cur_cnt;
                tab.last_autosave_at = Instant::now();
                student::save_autosave_draft(&tab.path, &tab.annotations);
            }
        }
    }

    fn poll_translator_events(&mut self) {
        while let Ok(resp) = self.translator.rx.try_recv() {
            if resp.req_id != self.translator_panel.req_id {
                continue;
            }
            self.translator_panel.loading = false;
            self.translator_panel.detected_lang = resp.detected_lang;
            match resp.translated {
                Ok(out) => {
                    self.translator_panel.translated_text = out;
                    self.translator_panel.error = None;
                }
                Err(err) => {
                    self.translator_panel.error = Some(err);
                }
            }
        }
    }

    fn paste_image_from_clipboard(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        if tab.pages.is_empty() {
            return;
        }
        let Ok(mut cb) = arboard::Clipboard::new() else {
            return;
        };
        let Ok(img) = cb.get_image() else {
            self.show_toast("Clipboard does not contain an image to paste");
            return;
        };
        let w = img.width;
        let h = img.height;
        let rgba = img.bytes.into_owned();
        let Some(rgba_img) = image::RgbaImage::from_raw(w as u32, h as u32, rgba.clone()) else {
            return;
        };
        let mut png_bytes = Vec::new();
        let mut cursor = std::io::Cursor::new(&mut png_bytes);
        if image::DynamicImage::ImageRgba8(rgba_img)
            .write_to(&mut cursor, image::ImageFormat::Png)
            .is_err()
        {
            self.show_toast("Failed to encode clipboard image");
            return;
        }
        let aspect = (h as f32 / w.max(1) as f32).clamp(0.15, 3.0);
        let box_w = 0.36f32;
        let box_h = (box_w * aspect * 0.77).clamp(0.06, 0.55);
        let x0 = (0.5 - box_w * 0.5).clamp(0.05, 0.9);
        let y0 = (0.5 - box_h * 0.5).clamp(0.05, 0.9);
        let page_index = tab.current_page;
        tab.annotations.push(AnnotationItem::ImageStamp {
            page_index,
            rect: [x0, y0, x0 + box_w, y0 + box_h],
            png_bytes,
            width: w,
            height: h,
            rgba,
        });
        tab.redo_stack.clear();
        tab.selected_annot = Some(tab.annotations.len() - 1);
        self.active_tool = ActiveTool::Select;
        self.show_toast("Pasted image onto page — drag to move or use corner handle to resize!");
    }

    fn insert_image_from_disk(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Insert Image onto PDF")
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "PNG", "JPG", "JPEG"])
            .pick_file()
        else {
            return;
        };
        let Ok(dyn_img) = image::open(&path) else {
            self.show_toast("Could not decode selected image file");
            return;
        };
        let rgba_img = dyn_img.to_rgba8();
        let (w, h) = (rgba_img.width() as usize, rgba_img.height() as usize);
        let rgba = rgba_img.into_raw();
        let mut png_bytes = Vec::new();
        let mut cursor = std::io::Cursor::new(&mut png_bytes);
        if dyn_img.write_to(&mut cursor, image::ImageFormat::Png).is_err() {
            self.show_toast("Could not prepare image for PDF embedding");
            return;
        }
        self.active_tool = ActiveTool::PlaceImage {
            png_bytes,
            width: w,
            height: h,
            rgba,
        };
        self.show_toast("Click anywhere on the PDF page to place the image");
    }

    fn poll_auto_reload(&mut self) {
        if !self.config.auto_reload {
            return;
        }
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        if tab.loading || tab.is_presentation {
            return;
        }
        if tab.last_mtime_check.elapsed() < Duration::from_millis(1200) {
            return;
        }
        tab.last_mtime_check = Instant::now();
        if let Ok(meta) = std::fs::metadata(&tab.path) {
            if let Ok(mtime) = meta.modified() {
                if let Some(prev) = tab.last_file_mtime {
                    if mtime > prev {
                        tab.last_file_mtime = Some(mtime);
                        let doc_id = tab.id;
                        let path = tab.path.clone();
                        let _ = self.engine.tx.send(WorkerCmd::ReloadDocument { doc_id, path });
                    }
                } else {
                    tab.last_file_mtime = Some(mtime);
                }
            }
        }
    }

    fn ensure_image_textures(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        for ann in &tab.annotations {
            if let AnnotationItem::ImageStamp {
                png_bytes,
                width,
                height,
                rgba,
                ..
            } = ann
            {
                let key = image_stamp_key(png_bytes, *width, *height);
                if !self.image_textures.contains_key(&key) && rgba.len() == width * height * 4 {
                    let img = ColorImage::from_rgba_unmultiplied([*width, *height], rgba);
                    let tex = ctx.load_texture(
                        format!("img_stamp_{key}"),
                        img,
                        TextureOptions::LINEAR,
                    );
                    self.image_textures.insert(key, tex);
                }
            }
        }
    }

    fn open_file_dialog(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .set_title("Open PDF, Presentation, or Document")
            .add_filter(
                "All Supported (PDF, PPTX, ODP, DOCX, MD, TXT)",
                &[
                    "pdf", "PDF", "pptx", "PPTX", "odp", "ODP", "docx", "DOCX", "md", "MD",
                    "markdown", "txt", "TXT",
                ],
            )
            .add_filter("PDF Documents", &["pdf", "PDF"])
            .add_filter("Presentations (PPTX, ODP)", &["pptx", "PPTX", "odp", "ODP"])
            .add_filter(
                "Documents (DOCX, Markdown, Text)",
                &["docx", "DOCX", "md", "MD", "txt", "TXT"],
            )
            .pick_files()
        {
            for path in files {
                self.open_path(path);
            }
        }
    }

    fn open_path(&mut self, path: PathBuf) {
        if let Some(existing_idx) = self.tabs.iter().position(|t| t.path == path) {
            self.active_tab = existing_idx;
            return;
        }
        let doc_id = self.next_doc_id;
        self.next_doc_id += 1;
        let initial_page = self.config.last_page_for(&path);
        self.tabs
            .push(DocumentTab::new(doc_id, path.clone(), initial_page));
        self.active_tab = self.tabs.len() - 1;
        let _ = self.engine.tx.send(WorkerCmd::Open {
            doc_id,
            path,
            password: None,
        });
    }

    fn close_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(idx);
        if !tab.pages.is_empty() {
            self.config
                .record_recent(&tab.path, tab.current_page, tab.pages.len());
        }
        let _ = self.engine.tx.send(WorkerCmd::Close { doc_id: tab.id });
        if self.active_tab >= self.tabs.len() && !self.tabs.is_empty() {
            self.active_tab = self.tabs.len() - 1;
        }
    }

    fn save_active_doc(&mut self, save_as: bool) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let force_save_as = save_as || tab.is_presentation;
        let dest = if force_save_as {
            let default_name = if tab.is_presentation {
                let stem = tab
                    .path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("presentation");
                format!("{stem}.pdf")
            } else {
                tab.title.clone()
            };
            let Some(p) = rfd::FileDialog::new()
                .set_title("Save PDF As")
                .set_file_name(&default_name)
                .add_filter("PDF Document", &["pdf"])
                .save_file()
            else {
                return;
            };
            p
        } else {
            tab.path.clone()
        };

        let in_place = !tab.is_presentation && dest == tab.path;
        let _ = self.engine.tx.send(WorkerCmd::SaveDocument {
            doc_id: tab.id,
            dest_path: dest,
            in_place,
            annotations: tab.annotations.clone(),
        });
        self.show_toast("Saving PDF...");
    }

    fn start_native_print(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        if tab.pages.is_empty() {
            return;
        }
        if let Some(job) = print_win::show_native_print_dialog(tab.pages.len()) {
            let _ = self.engine.tx.send(WorkerCmd::PrintDocument {
                doc_id: tab.id,
                job,
                title: tab.title.clone(),
            });
            self.show_toast("Preparing pages for printer...");
        }
    }

    fn start_images_to_pdf(&mut self) {
        let Some(images) = rfd::FileDialog::new()
            .set_title("Select Images to Combine into PDF")
            .add_filter("Images", &["png", "jpg", "jpeg", "PNG", "JPG", "JPEG"])
            .pick_files()
        else {
            return;
        };
        if images.is_empty() {
            return;
        }
        let Some(dest) = rfd::FileDialog::new()
            .set_title("Save PDF Created from Images")
            .set_file_name("images.pdf")
            .add_filter("PDF Document", &["pdf"])
            .save_file()
        else {
            return;
        };
        let _ = self.engine.tx.send(WorkerCmd::ImagesToPdf {
            image_paths: images,
            dest_path: dest,
        });
        self.show_toast("Converting images to PDF...");
    }

    fn poll_engine_events(&mut self, ctx: &egui::Context) {
        while let Ok(evt) = self.engine.rx.try_recv() {
            match evt {
                WorkerEvent::EngineError(err) => {
                    self.engine_error = Some(err);
                }
                WorkerEvent::Opened {
                    doc_id,
                    path,
                    pages,
                    outline,
                    metadata,
                    form_fields,
                    slide_notes,
                    is_presentation,
                    file_size,
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == doc_id) {
                        let page_count = pages.len();
                        tab.loading = false;
                        tab.error = None;
                        tab.pages = pages;
                        tab.outline = outline;
                        tab.metadata = metadata;
                        tab.form_fields = form_fields;
                        tab.slide_notes = slide_notes;
                        tab.is_presentation = is_presentation;
                        tab.file_size = file_size;
                        tab.last_file_mtime =
                            std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                        tab.selected_pages.clear();
                        self.reflow_text_cache.retain(|(id, _), _| *id != doc_id);
                        self.reflow_in_flight.retain(|(id, _)| *id != doc_id);
                        if is_presentation {
                            tab.zoom_mode = ZoomMode::FitPage;
                        }
                        if tab.current_page >= page_count && page_count > 0 {
                            tab.current_page = 0;
                        }
                        tab.split_page = (tab.current_page + 1).min(page_count.saturating_sub(1));
                        tab.page_input = (tab.current_page + 1).to_string();
                        if tab.current_page > 0 {
                            tab.pending_scroll_to_page = Some(tab.current_page);
                        }
                        self.config.record_recent(&path, tab.current_page, page_count);
                        // Request background bibliography parse for inline [12] citation hover!
                        let _ = self.engine.tx.send(WorkerCmd::ExtractReferences { doc_id });
                        // Restore crash-protected unsaved annotations / study tapes if present!
                        let draft = student::load_autosave_draft(&path);
                        let restored_cnt = draft.len();
                        if restored_cnt > 0 {
                            tab.annotations = draft;
                            tab.last_autosave_count = restored_cnt;
                        }
                        if restored_cnt > 0 && !is_presentation {
                            self.show_toast(format!(
                                "Restored {restored_cnt} auto-saved annotation(s) / study tape(s)"
                            ));
                        }
                    }
                    if is_presentation {
                        self.show_toast(
                            "Presentation loaded! Press F5 for Slideshow or Ctrl+S to export PDF.",
                        );
                    }
                }
                WorkerEvent::PagesMutated {
                    doc_id,
                    pages,
                    form_fields,
                    message,
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == doc_id) {
                        tab.pages = pages;
                        tab.form_fields = form_fields;
                        tab.dirty = true;
                        tab.stats = None;
                        tab.clear_all_caches();
                        if !tab.pages.is_empty() && tab.current_page >= tab.pages.len() {
                            tab.current_page = tab.pages.len() - 1;
                            tab.page_input = (tab.current_page + 1).to_string();
                        }
                    }
                    self.show_toast(message);
                }
                WorkerEvent::PasswordRequired {
                    doc_id,
                    path,
                    wrong_password,
                } => {
                    self.password_prompt = Some(PasswordPrompt {
                        doc_id,
                        path,
                        input: String::new(),
                        wrong_password,
                    });
                }
                WorkerEvent::OpenFailed { doc_id, error } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == doc_id) {
                        tab.loading = false;
                        tab.error = Some(error);
                    }
                }
                WorkerEvent::PageRendered {
                    doc_id,
                    page_index,
                    width,
                    height,
                    rgba,
                    is_thumbnail,
                    rotation_steps,
                    paper_theme,
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == doc_id) {
                        let image = ColorImage::from_rgba_unmultiplied([width, height], &rgba);
                        let tex_name = if is_thumbnail {
                            format!("thumb-{doc_id}-{page_index}")
                        } else {
                            format!("page-{doc_id}-{page_index}")
                        };
                        let handle = ctx.load_texture(tex_name, image, TextureOptions::LINEAR);
                        tab.lru_clock += 1;
                        let entry = CachedTexture {
                            handle,
                            rendered_width_px: width as u32,
                            rotation_steps,
                            paper_theme,
                            last_used: tab.lru_clock,
                        };
                        if is_thumbnail {
                            tab.in_flight_thumbs.remove(&page_index);
                            tab.thumb_cache.insert(page_index, entry);
                        } else {
                            tab.in_flight_pages.remove(&page_index);
                            tab.page_cache.insert(page_index, entry);
                        }
                        tab.evict_caches();
                    }
                }
                WorkerEvent::PageDataReady {
                    doc_id,
                    page_index,
                    chars,
                    links,
                    text_blocks,
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == doc_id) {
                        tab.page_data.insert(
                            page_index,
                            PageInteractiveData {
                                chars,
                                links,
                                text_blocks,
                            },
                        );
                    }
                }
                WorkerEvent::SearchFinished {
                    doc_id,
                    search_id,
                    matches,
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == doc_id) {
                        if tab.search_id == search_id {
                            tab.searching = false;
                            tab.search_hits = matches;
                            tab.active_hit = 0;
                            if let Some(first) = tab.search_hits.first() {
                                let p = first.page_index;
                                tab.jump_to_page(p);
                            }
                        }
                    }
                }
                WorkerEvent::PageTextExtracted { page_index, text } => {
                    if text.trim().is_empty() {
                        self.show_toast(format!("Page {} has no selectable text", page_index + 1));
                    } else if let Ok(mut cb) = arboard::Clipboard::new() {
                        if cb.set_text(text).is_ok() {
                            self.show_toast(format!(
                                "Copied text from page {} to clipboard",
                                page_index + 1
                            ));
                        }
                    }
                }
                WorkerEvent::StatsReady { doc_id, stats } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == doc_id) {
                        tab.stats = Some(stats);
                    }
                }
                WorkerEvent::SavedDocument {
                    doc_id,
                    dest_path,
                    in_place,
                    file_size,
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == doc_id) {
                        tab.file_size = file_size;
                        // Keep non-destructive StudyTape & VoiceNote overlays intact across PDF saves!
                        tab.annotations.retain(|a| {
                            matches!(
                                a,
                                AnnotationItem::StudyTape { .. }
                                    | AnnotationItem::VoiceNote { .. }
                            )
                        });
                        tab.last_autosave_count = tab.annotations.len();
                        student::save_autosave_draft(&dest_path, &tab.annotations);
                        tab.dirty = false;
                        tab.clear_all_caches();
                        tab.last_file_mtime =
                            std::fs::metadata(&dest_path).and_then(|m| m.modified()).ok();
                        if !in_place {
                            tab.path = dest_path.clone();
                            tab.title = dest_path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("Document.pdf")
                                .to_string();
                        }
                    }
                    self.show_toast(format!("Saved PDF to {}", dest_path.display()));
                }
                WorkerEvent::SnapshotReady {
                    width,
                    height,
                    rgba,
                    saved_path,
                } => {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_image(arboard::ImageData {
                            width,
                            height,
                            bytes: Cow::Owned(rgba),
                        });
                    }
                    if let Some(p) = saved_path {
                        self.show_toast(format!(
                            "Snapshot ({width}×{height}) copied & saved to {}",
                            p.display()
                        ));
                    } else {
                        self.show_toast(format!(
                            "Snapshot ({width}×{height}) copied to clipboard! Press Ctrl+V anywhere."
                        ));
                    }
                }
                WorkerEvent::ToolMessage { text, open_pdf } => {
                    self.show_toast(text);
                    if let Some(p) = open_pdf {
                        self.open_path(p);
                    }
                }
                WorkerEvent::OcrReady { page_index, text } => {
                    self.ocr_dialog.open = true;
                    self.ocr_dialog.loading = false;
                    self.ocr_dialog.page_index = page_index;
                    self.ocr_dialog.text = if text.trim().is_empty() {
                        "(No recognizable text found on this page)".to_string()
                    } else {
                        text
                    };
                }
                WorkerEvent::ReadAloudText { page_index, text } => {
                    let vid = self.config.default_voice_id.clone();
                    let vname = audio::voice_by_id(&vid).display_label();
                    match self.audio.speak(&text, &vid) {
                        Ok(()) => {
                            self.show_toast(format!(
                                "Reading page {} aloud ({vname})...",
                                page_index + 1
                            ));
                        }
                        Err(e) => self.show_toast(e),
                    }
                }
                WorkerEvent::TranslatePageText { page_index, text } => {
                    if text.trim().is_empty() {
                        self.show_toast(format!(
                            "Page {} has no selectable text (try OCR Page first!)",
                            page_index + 1
                        ));
                    } else {
                        self.request_translation(text);
                        self.show_toast(format!("Translating page {}...", page_index + 1));
                    }
                }
                WorkerEvent::ReflowTextReady {
                    doc_id,
                    page_index,
                    text,
                } => {
                    self.reflow_in_flight.remove(&(doc_id, page_index));
                    self.reflow_text_cache.insert((doc_id, page_index), text);
                }
                WorkerEvent::AuditReady { doc_id: _, report } => {
                    self.audit_dialog.loading = false;
                    self.audit_dialog.report = Some(report);
                }
                WorkerEvent::VisualDiffReady(res) => {
                    let img = ColorImage::from_rgba_unmultiplied(
                        [res.width, res.height],
                        &res.diff_rgba,
                    );
                    let tex = ctx.load_texture(
                        format!("visual_diff_{}", res.page_index),
                        img,
                        TextureOptions::LINEAR,
                    );
                    self.diff_dialog.page_index = res.page_index;
                    self.diff_dialog.total_other_pages = res.total_other_pages;
                    self.diff_dialog.changed_pct = res.changed_pct;
                    self.diff_dialog.diff_tex = Some(tex);
                    self.diff_dialog.loading = false;
                }
                WorkerEvent::ReferencesReady { doc_id, refs } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == doc_id) {
                        tab.references = refs;
                    }
                }
                WorkerEvent::FolderSearchHit {
                    search_id,
                    file,
                    page_index,
                    snippet,
                } => {
                    if self.folder_search_dialog.search_id == search_id {
                        self.folder_search_dialog.hits.push(FolderSearchHit {
                            file,
                            page_index,
                            snippet,
                        });
                    }
                }
                WorkerEvent::FolderSearchDone {
                    search_id,
                    scanned_files,
                    total_hits: _,
                } => {
                    if self.folder_search_dialog.search_id == search_id {
                        self.folder_search_dialog.searching = false;
                        self.folder_search_dialog.scanned_files = scanned_files;
                    }
                }
                WorkerEvent::ToolError(err) => {
                    self.ocr_dialog.loading = false;
                    self.audit_dialog.loading = false;
                    self.diff_dialog.loading = false;
                    self.show_toast(format!("Error: {err}"));
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let wants_kb = ctx.egui_wants_keyboard_input();

        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O)) {
            self.open_file_dialog();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            self.command_palette_open = !self.command_palette_open;
            if self.command_palette_open {
                self.command_palette_query.clear();
                self.focus_cmd_input = true;
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N)) {
            self.notebook_dialog.open = true;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F9)) && !self.tabs.is_empty() {
            self.zen_mode = !self.zen_mode;
            self.show_toast(if self.zen_mode {
                "Zen Mode ON — press F9 or Esc to restore chrome"
            } else {
                "Zen Mode OFF"
            });
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F11)) {
            self.is_fullscreen = !self.is_fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.is_fullscreen));
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) && !self.tabs.is_empty() {
            self.toggle_slideshow(ctx);
        }

        if self.slideshow_mode {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.exit_slideshow(ctx);
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::L)) {
                self.slideshow_laser = !self.slideshow_laser;
                if self.slideshow_laser {
                    self.slideshow_pen = false;
                }
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::P)) {
                self.slideshow_pen = !self.slideshow_pen;
                if self.slideshow_pen {
                    self.slideshow_laser = false;
                }
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::N)) {
                self.slideshow_notes = !self.slideshow_notes;
            } else if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                if ctx.input_mut(|i| {
                    i.consume_key(Modifiers::NONE, Key::Space)
                        || i.consume_key(Modifiers::NONE, Key::ArrowRight)
                        || i.consume_key(Modifiers::NONE, Key::ArrowDown)
                        || i.consume_key(Modifiers::NONE, Key::PageDown)
                }) && !tab.pages.is_empty()
                {
                    tab.jump_to_page((tab.current_page + 1).min(tab.pages.len() - 1));
                } else if ctx.input_mut(|i| {
                    i.consume_key(Modifiers::NONE, Key::ArrowLeft)
                        || i.consume_key(Modifiers::NONE, Key::ArrowUp)
                        || i.consume_key(Modifiers::NONE, Key::PageUp)
                        || i.consume_key(Modifiers::NONE, Key::Backspace)
                }) {
                    tab.jump_to_page(tab.current_page.saturating_sub(1));
                }
            }
            return;
        }

        if self.tabs.is_empty() {
            return;
        }

        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
            self.save_active_doc(false);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::P)) {
            self.start_native_print();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::W)) {
            let idx = self.active_tab;
            self.close_tab(idx);
            return;
        }
        if self.tabs.len() > 1 && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Tab)) {
            self.active_tab = (self.active_tab + 1) % self.tabs.len();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.search_open = true;
                tab.focus_search_input = true;
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) && !wants_kb {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                if let Some(item) = tab.annotations.pop() {
                    tab.redo_stack.push(item);
                    tab.selected_annot = None;
                    self.show_toast("Undid annotation (Ctrl+Y to redo)");
                }
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Y)) && !wants_kb {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                if let Some(item) = tab.redo_stack.pop() {
                    tab.annotations.push(item);
                    self.show_toast("Redid annotation");
                }
            }
        }
        if !wants_kb
            && ctx.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Delete)
                    || i.consume_key(Modifiers::NONE, Key::Backspace)
            })
        {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                if let Some(idx) = tab.selected_annot.take() {
                    if idx < tab.annotations.len() {
                        let removed = tab.annotations.remove(idx);
                        tab.redo_stack.push(removed);
                        self.show_toast("Deleted selected annotation (Ctrl+Y to restore)");
                    }
                }
            }
        }
        // Ctrl+C copies selected PDF text!
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::C)) && !wants_kb {
            if let Some(tab) = self.tabs.get(self.active_tab) {
                if let Some((_, text, _)) = tab.selected_text_and_rects() {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        if cb.set_text(text).is_ok() {
                            self.show_toast("Copied selected text to clipboard");
                        }
                    }
                }
            }
        }
        // Ctrl+V pastes clipboard image directly onto current PDF page!
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::V)) && !wants_kb {
            self.paste_image_from_clipboard();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if self.middle_autoscroll_anchor.is_some() {
                self.middle_autoscroll_anchor = None;
            } else if self.command_palette_open {
                self.command_palette_open = false;
            } else if self.zen_mode {
                self.zen_mode = false;
            } else if self.show_info_modal {
                self.show_info_modal = false;
            } else if self.show_forms_modal {
                self.show_forms_modal = false;
            } else if self.active_tool != ActiveTool::Select {
                self.active_tool = ActiveTool::Select;
            } else if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                if tab.selection.is_some() {
                    tab.selection = None;
                } else if tab.search_open {
                    tab.search_open = false;
                    tab.search_hits.clear();
                } else if self.is_fullscreen {
                    self.is_fullscreen = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                }
            }
        }
        if ctx.input_mut(|i| {
            i.consume_key(Modifiers::COMMAND, Key::Plus)
                || i.consume_key(Modifiers::COMMAND, Key::Equals)
        }) {
            self.adjust_zoom(1.15);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Minus)) {
            self.adjust_zoom(1.0 / 1.15);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Num0)) {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.zoom_mode = ZoomMode::Custom;
                tab.zoom = 1.0;
                tab.invalidate_renders();
            }
        }

        if wants_kb {
            return;
        }

        let view_mode = self.config.view_mode;
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let step = match view_mode {
            ViewMode::BookSpread | ViewMode::BookSpreadCover => 2,
            _ => 1,
        };
        if ctx.input_mut(|i| {
            i.consume_key(Modifiers::NONE, Key::ArrowRight)
                || i.consume_key(Modifiers::NONE, Key::PageDown)
        }) && !tab.pages.is_empty()
        {
            tab.jump_to_page((tab.current_page + step).min(tab.pages.len() - 1));
        }
        if ctx.input_mut(|i| {
            i.consume_key(Modifiers::NONE, Key::ArrowLeft)
                || i.consume_key(Modifiers::NONE, Key::PageUp)
        }) {
            tab.jump_to_page(tab.current_page.saturating_sub(step));
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Home)) {
            tab.jump_to_page(0);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::End)) && !tab.pages.is_empty() {
            let last = tab.pages.len() - 1;
            tab.jump_to_page(last);
        }
        if !wants_kb && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::A)) {
            self.annotate_dock_open = !self.annotate_dock_open;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::R)) {
            tab.rotation_steps = (tab.rotation_steps + 1) % 4;
            tab.invalidate_renders();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::W)) {
            tab.zoom_mode = ZoomMode::FitWidth;
            tab.invalidate_renders();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F)) {
            tab.zoom_mode = ZoomMode::FitPage;
            tab.invalidate_renders();
        }
        // Vim-style power navigation (j/k/g/G)
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::J)) && !tab.pages.is_empty() {
            tab.jump_to_page((tab.current_page + 1).min(tab.pages.len() - 1));
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::K)) {
            tab.jump_to_page(tab.current_page.saturating_sub(1));
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::G)) && !tab.pages.is_empty() {
            let last = tab.pages.len() - 1;
            tab.jump_to_page(last);
        } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::G)) {
            tab.jump_to_page(0);
        }
    }

    fn adjust_zoom(&mut self, factor: f32) {
        let avail = self.last_viewport_size;
        let view_mode = self.config.view_mode;
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            let current = tab.effective_zoom(avail, view_mode);
            tab.zoom_mode = ZoomMode::Custom;
            tab.zoom = (current * factor).clamp(0.2, 5.0);
            tab.invalidate_renders();
        }
    }

    fn trigger_search(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        tab.search_id = tab.search_id.wrapping_add(1);
        if tab.search_query.trim().is_empty() {
            tab.searching = false;
            tab.search_hits.clear();
            return;
        }
        tab.searching = true;
        let _ = self.engine.tx.send(WorkerCmd::Search {
            doc_id: tab.id,
            search_id: tab.search_id,
            query: tab.search_query.clone(),
            case_sensitive: tab.search_case_sensitive,
            use_regex: tab.search_regex,
        });
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("pdf"))
                        .unwrap_or(false)
                        || presentation::is_presentation_file(p)
                        || documents::is_document_file(p)
                })
                .collect()
        });
        for path in dropped {
            self.open_path(path);
        }
    }

    /// Modern Studio Top Chrome: ONLY 2 sleek bars (Unified Tab/Action bar + Calm Primary Toolbar)
    fn render_top_chrome(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let pal = self.config.theme.palette();
        let has_doc = !self.tabs.is_empty();

        let mut open_clicked = false;
        let mut save_clicked = false;
        let mut save_as_clicked = false;
        let mut print_clicked = false;
        let mut toggle_slideshow_clicked = false;
        let mut insert_image_clicked = false;
        let mut extract_imgs_clicked = false;
        let mut images_to_pdf_clicked = false;
        let mut open_cite_clicked = false;
        let mut zoom_delta: Option<f32> = None;
        let mut set_zoom_mode: Option<ZoomMode> = None;
        let mut set_paper_theme: Option<PaperTheme> = None;
        let mut set_view_mode: Option<ViewMode> = None;
        let mut compute_stats_doc: Option<u64> = None;
        let mut cmd_to_send: Option<WorkerCmd> = None;

        // BAR 1: Unified Tab Bar + Global Quick Actions (36px)
        egui::Panel::top("studio_tab_bar")
            .exact_size(36.0)
            .frame(
                Frame::new()
                    .fill(pal.tab_bar)
                    .stroke(Stroke::new(1.0, pal.border.gamma_multiply(0.65)))
                    .inner_margin(Margin::symmetric(10, 4)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let mut to_close: Option<usize> = None;

                    if !has_doc {
                        ui.label(
                            RichText::new("Rust PDF")
                                .size(13.5)
                                .strong()
                                .color(pal.accent_soft),
                        );
                        ui.label(
                            RichText::new(format!("v{} Studio", updater::CURRENT_VERSION))
                                .size(11.0)
                                .color(ui.visuals().weak_text_color()),
                        );
                    } else {
                        for i in 0..self.tabs.len() {
                            let selected = i == self.active_tab;
                            let has_unsaved = self.tabs[i].dirty
                                || self.tabs[i]
                                    .annotations
                                    .iter()
                                    .any(|a| !matches!(a, AnnotationItem::StudyTape { .. }));
                            let dirty_mark = if has_unsaved { " *" } else { "" };
                            let title = format!(
                                "{}{}",
                                truncate_middle(&self.tabs[i].title, 24),
                                dirty_mark
                            );

                            let tab_frame = Frame::new()
                                .fill(if selected {
                                    pal.ribbon_bar
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(Margin::symmetric(10, 4))
                                .stroke(if selected {
                                    Stroke::new(1.0, pal.border)
                                } else {
                                    Stroke::NONE
                                });

                            let resp = tab_frame.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if selected {
                                        let (dot, _) = ui.allocate_exact_size(
                                            Vec2::splat(6.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().circle_filled(dot.center(), 3.0, pal.accent);
                                    }
                                    let label = ui.add(
                                        egui::Label::new(
                                            RichText::new(&title).size(12.0).strong().color(
                                                if selected {
                                                    ui.visuals().strong_text_color()
                                                } else {
                                                    ui.visuals().weak_text_color()
                                                },
                                            ),
                                        )
                                        .sense(Sense::click()),
                                    );
                                    if label.clicked() {
                                        self.active_tab = i;
                                    }
                                    if label.middle_clicked() {
                                        to_close = Some(i);
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new("×").size(12.5))
                                                .frame(false),
                                        )
                                        .clicked()
                                    {
                                        to_close = Some(i);
                                    }
                                });
                            });
                            if resp.response.clicked() {
                                self.active_tab = i;
                            }
                        }

                        if ui
                            .add(
                                egui::Button::new(RichText::new("+").size(14.0).strong())
                                    .frame(false)
                                    .min_size(Vec2::new(24.0, 22.0)),
                            )
                            .on_hover_text("Open another file (Ctrl+O)")
                            .clicked()
                        {
                            open_clicked = true;
                        }
                    }

                    // Right side: Compact Theme picker, Command Palette, Save, New, Open
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;

                        let cur_theme = self.config.theme;
                        egui::ComboBox::from_id_salt("studio_theme_picker")
                            .width(106.0)
                            .selected_text(cur_theme.label())
                            .show_ui(ui, |ui| {
                                for &mode in ThemeMode::ALL {
                                    let mp = mode.palette();
                                    ui.horizontal(|ui| {
                                        let (dot_r, _) = ui.allocate_exact_size(
                                            Vec2::splat(11.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().circle_filled(dot_r.center(), 4.5, mp.accent);
                                        if ui
                                            .selectable_label(cur_theme == mode, mode.label())
                                            .clicked()
                                        {
                                            self.config.theme = mode;
                                            apply_theme(&ctx, mode);
                                            self.config.save();
                                        }
                                    });
                                }
                            });

                        if icons::animated_icon_pill(
                            ui,
                            "top_cmd",
                            Icon::Command,
                            "Cmd",
                            self.command_palette_open,
                            pal.accent,
                        )
                        .on_hover_text("Command Palette (Ctrl+K)")
                        .clicked()
                        {
                            self.command_palette_open = !self.command_palette_open;
                            if self.command_palette_open {
                                self.command_palette_query.clear();
                                self.focus_cmd_input = true;
                            }
                        }

                        if let Some(avail_ver) = self.updater.available_version_badge() {
                            if icons::animated_primary_btn(
                                ui,
                                "top_upd_avail",
                                Icon::Updates,
                                &format!("Update v{avail_ver}"),
                                Color32::from_rgb(16, 185, 129),
                                Vec2::new(0.0, 25.0),
                            )
                            .on_hover_text("New Rust PDF update available — click to install")
                            .clicked()
                            {
                                self.update_dialog.open = true;
                            }
                        } else if icons::animated_icon_pill(
                            ui,
                            "top_updates",
                            Icon::Updates,
                            "Updates",
                            self.update_dialog.open,
                            pal.accent,
                        )
                        .on_hover_text(format!("Software Updates (v{})", updater::CURRENT_VERSION))
                        .clicked()
                        {
                            self.update_dialog.open = !self.update_dialog.open;
                        }

                        if has_doc {
                            if icons::animated_icon_pill(
                                ui,
                                "top_save",
                                Icon::Save,
                                "Save",
                                false,
                                pal.accent,
                            )
                            .on_hover_text("Save edits into PDF (Ctrl+S)")
                            .clicked()
                            {
                                save_clicked = true;
                            }
                        }

                        if icons::animated_icon_pill(
                            ui,
                            "top_new",
                            Icon::FilePlus,
                            "New",
                            self.notebook_dialog.open,
                            pal.accent,
                        )
                        .on_hover_text("Create Blank/Lined/Dotted/Grid Notebook PDF (Ctrl+N)")
                        .clicked()
                        {
                            self.notebook_dialog.open = true;
                        }

                        if icons::animated_primary_btn(
                            ui,
                            "top_open",
                            Icon::FolderOpen,
                            "Open",
                            pal.accent,
                            Vec2::new(66.0, 25.0),
                        )
                        .on_hover_text("Open PDF, PPTX, ODP, DOCX, MD, or TXT (Ctrl+O)")
                        .clicked()
                        {
                            open_clicked = true;
                        }
                    });

                    if let Some(idx) = to_close {
                        self.close_tab(idx);
                    }
                });
            });

        // BAR 2: Calm Primary Studio Toolbar (38px — ONLY shown when a document is open!)
        if has_doc && !self.tabs.is_empty() {
            egui::Panel::top("studio_toolbar")
                .exact_size(38.0)
                .frame(
                    Frame::new()
                        .fill(pal.ribbon_bar)
                        .stroke(Stroke::new(1.0, pal.border))
                        .inner_margin(Margin::symmetric(10, 5)),
                )
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        // Left: Page Stepper + Zoom Stepper
                        {
                            let tab = &mut self.tabs[self.active_tab];
                            let page_count = tab.pages.len();
                            if icons::mini_icon_btn(
                                ui,
                                "tb_prev_page",
                                Icon::ChevronLeft,
                                tab.current_page > 0,
                                pal.accent,
                            )
                            .on_hover_text("Previous page")
                            .clicked()
                            {
                                tab.jump_to_page(tab.current_page - 1);
                            }
                            let page_edit = ui.add(
                                egui::TextEdit::singleline(&mut tab.page_input)
                                    .desired_width(34.0)
                                    .align(egui::Align2::CENTER_CENTER),
                            );
                            if page_edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                if let Ok(p) = tab.page_input.trim().parse::<usize>() {
                                    if p >= 1 && p <= page_count {
                                        tab.jump_to_page(p - 1);
                                    } else {
                                        tab.page_input = (tab.current_page + 1).to_string();
                                    }
                                } else {
                                    tab.page_input = (tab.current_page + 1).to_string();
                                }
                            }
                            ui.label(
                                RichText::new(format!("/ {page_count}"))
                                    .size(11.6)
                                    .color(ui.visuals().weak_text_color()),
                            );
                            if icons::mini_icon_btn(
                                ui,
                                "tb_next_page",
                                Icon::ChevronRight,
                                page_count > 0 && tab.current_page + 1 < page_count,
                                pal.accent,
                            )
                            .on_hover_text("Next page")
                            .clicked()
                            {
                                tab.jump_to_page(tab.current_page + 1);
                            }

                            ui.separator();

                            if icons::mini_icon_btn(ui, "tb_zoom_out", Icon::Minus, true, pal.accent)
                                .on_hover_text("Zoom out (Ctrl+-)")
                                .clicked()
                            {
                                zoom_delta = Some(1.0 / 1.15);
                            }
                            let pct = (tab
                                .effective_zoom(self.last_viewport_size, self.config.view_mode)
                                * 100.0)
                                .round() as i32;
                            ui.label(RichText::new(format!("{pct}%")).size(11.6).monospace());
                            if icons::mini_icon_btn(ui, "tb_zoom_in", Icon::Plus, true, pal.accent)
                                .on_hover_text("Zoom in (Ctrl++)")
                                .clicked()
                            {
                                zoom_delta = Some(1.15);
                            }
                        }

                        ui.separator();

                        // Center: 4 Clean Grouped Dropdown Menus with crisp GPU ChevronDown carets!
                        studio_menu_btn(ui, "View", |ui| {
                            ui.set_min_width(210.0);
                            ui.label(RichText::new("Fit & Layout").size(11.0).strong().color(pal.accent_soft));
                            if ui.button("Fit Width (W)").clicked() {
                                set_zoom_mode = Some(ZoomMode::FitWidth);
                                ui.close();
                            }
                            if ui.button("Fit Page (F)").clicked() {
                                set_zoom_mode = Some(ZoomMode::FitPage);
                                ui.close();
                            }
                            if ui.button("Rotate View 90° CW (R)").clicked() {
                                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                                    tab.rotation_steps = (tab.rotation_steps + 1) % 4;
                                    tab.invalidate_renders();
                                }
                                ui.close();
                            }
                            ui.horizontal(|ui| {
                                for mode in [
                                    ViewMode::Continuous,
                                    ViewMode::SinglePage,
                                    ViewMode::BookSpread,
                                    ViewMode::BookSpreadCover,
                                ] {
                                    if ui
                                        .selectable_label(self.config.view_mode == mode, mode.label())
                                        .clicked()
                                    {
                                        set_view_mode = Some(mode);
                                        ui.close();
                                    }
                                }
                            });
                            ui.separator();
                            ui.label(RichText::new("Paper Reading Theme").size(11.0).strong().color(pal.accent_soft));
                            for &pt in PaperTheme::ALL {
                                if ui
                                    .selectable_label(self.config.paper_theme == pt, pt.label())
                                    .clicked()
                                {
                                    set_paper_theme = Some(pt);
                                    ui.close();
                                }
                            }
                            ui.separator();
                            ui.label(RichText::new("Focus & Study Modes").size(11.0).strong().color(pal.accent_soft));
                            if ui.checkbox(&mut self.zen_mode, "Zen Mode (F9)").changed() {
                                ui.close();
                            }
                            if ui.checkbox(&mut self.focus_ruler, "Focus Reading Ruler").changed() {
                                ui.close();
                            }
                            if ui.checkbox(&mut self.reflow_mode, "Reflow / Text-Only Reader").changed() {
                                ui.close();
                            }
                            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                                if ui.checkbox(&mut tab.split_enabled, "Split-Screen Compare").changed() {
                                    ui.close();
                                }
                                let mut pinned = self.pinned_portal.is_some();
                                if ui.checkbox(&mut pinned, "Pin Current Page Portal").changed() {
                                    self.pinned_portal = if pinned {
                                        Some((tab.id, tab.current_page))
                                    } else {
                                        None
                                    };
                                    ui.close();
                                }
                            }
                            ui.checkbox(&mut self.auto_scroll, "Auto-Scroll");
                            if self.auto_scroll {
                                ui.add(
                                    egui::Slider::new(&mut self.auto_scroll_speed, 15.0..=180.0)
                                        .text("Speed"),
                                );
                            }
                            ui.separator();
                            if ui.checkbox(&mut self.config.auto_reload, "Live Auto-Reload (LaTeX/Typst)").changed() {
                                self.config.save();
                            }
                            if ui.checkbox(&mut self.config.restore_session, "Restore Tabs on Launch").changed() {
                                self.config.save();
                            }
                            if ui.button("Workspaces (Saved Tab Sets)...").clicked() {
                                self.workspace_dialog.open = true;
                                ui.close();
                            }
                        });

                        studio_menu_btn(ui, "Pages", |ui| {
                            ui.set_min_width(210.0);
                            let tab = &mut self.tabs[self.active_tab];
                            let doc_id = tab.id;
                            let cur = tab.current_page;
                            let page_count = tab.pages.len();
                            if ui.button("Page Organizer Grid").clicked() {
                                tab.organizer_mode = !tab.organizer_mode;
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Rotate Current Page CW").clicked() {
                                cmd_to_send = Some(WorkerCmd::RotatePagePermanent {
                                    doc_id,
                                    page_index: cur,
                                    clockwise: true,
                                });
                                ui.close();
                            }
                            if ui.button("Insert Blank Page After Current").clicked() {
                                cmd_to_send = Some(WorkerCmd::InsertBlankPage {
                                    doc_id,
                                    at_index: cur + 1,
                                });
                                ui.close();
                            }
                            if ui
                                .add_enabled(page_count > 1, egui::Button::new("Delete Current Page"))
                                .clicked()
                            {
                                tab.annotations.retain_mut(|a| a.remap_after_delete(cur));
                                cmd_to_send = Some(WorkerCmd::DeletePage {
                                    doc_id,
                                    page_index: cur,
                                });
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Crop Page Margins...").clicked() {
                                self.crop_dialog.open = true;
                                ui.close();
                            }
                            if ui.button("Headers, Footers & Page #...").clicked() {
                                self.header_footer_dialog.open = true;
                                ui.close();
                            }
                            if ui.button("Split & Extract Pages...").clicked() {
                                self.split_dialog.open = true;
                                ui.close();
                            }
                            if ui.button("N-Up Handout & Booklet Maker...").clicked() {
                                self.nup_dialog.open = true;
                                ui.close();
                            }
                            if ui.button("Merge PDFs...").clicked() {
                                self.merge_dialog.open = true;
                                ui.close();
                            }
                            if ui.button("Add Watermark...").clicked() {
                                self.watermark_dialog.open = true;
                                ui.close();
                            }
                            if ui.button("Extract All Embedded Images...").clicked() {
                                extract_imgs_clicked = true;
                                ui.close();
                            }
                        });

                        studio_menu_btn(ui, "Edit & Sign", |ui| {
                            ui.set_min_width(210.0);
                            if ui.button("Edit Existing PDF Text").clicked() {
                                self.active_tool = ActiveTool::EditText;
                                ui.close();
                            }
                            if ui.button("Hand Pan Tool").clicked() {
                                self.active_tool = ActiveTool::Hand;
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Signature Studio...").clicked() {
                                self.sig_studio.open = true;
                                ui.close();
                            }
                            let form_cnt = self.tabs[self.active_tab].form_fields.len();
                            if ui.button(format!("Fill Form Fields ({form_cnt})...")).clicked() {
                                self.show_forms_modal = true;
                                ui.close();
                            }
                            if ui.button("Insert Image onto Page (or Ctrl+V)").clicked() {
                                insert_image_clicked = true;
                                ui.close();
                            }
                            if ui.button("QR Code Generator & Stamp...").clicked() {
                                self.qr_dialog.open = true;
                                ui.close();
                            }
                            ui.separator();
                            ui.label(RichText::new("Quick Stamps").size(11.0).strong().color(pal.accent_soft));
                            ui.horizontal_wrapped(|ui| {
                                if ui.small_button("Check").clicked() {
                                    self.active_tool = ActiveTool::PlaceStamp(StampKind::Checkmark {
                                        color: [22, 163, 74, 255],
                                    });
                                    ui.close();
                                }
                                if ui.small_button("Cross").clicked() {
                                    self.active_tool = ActiveTool::PlaceStamp(StampKind::Cross {
                                        color: [220, 38, 38, 255],
                                    });
                                    ui.close();
                                }
                                if ui.small_button("Date").clicked() {
                                    self.active_tool = ActiveTool::PlaceStamp(StampKind::TextBadge {
                                        text: current_date_string(),
                                        color: [30, 58, 138, 255],
                                    });
                                    ui.close();
                                }
                                for (lbl, col) in [
                                    ("APPROVED", [22, 163, 74, 255]),
                                    ("CONFIDENTIAL", [220, 38, 38, 255]),
                                    ("DRAFT", [217, 119, 6, 255]),
                                    ("REVIEWED", [37, 99, 235, 255]),
                                ] {
                                    if ui.small_button(lbl).clicked() {
                                        self.active_tool = ActiveTool::PlaceStamp(StampKind::TextBadge {
                                            text: lbl.to_string(),
                                            color: col,
                                        });
                                        ui.close();
                                    }
                                }
                            });
                            ui.separator();
                            if ui.button("Save As PDF...").clicked() {
                                save_as_clicked = true;
                                ui.close();
                            }
                            if ui.button("Print Document (Ctrl+P)...").clicked() {
                                print_clicked = true;
                                ui.close();
                            }
                        });

                        studio_menu_btn(ui, "Tools", |ui| {
                            ui.set_min_width(230.0);
                            ui.label(RichText::new("Student & Research").size(11.0).strong().color(pal.accent_soft));
                            if ui.button("Search Course Folder (All PDFs)...").clicked() {
                                self.folder_search_dialog.open = true;
                                ui.close();
                            }
                            if ui.button("Cite This Document (APA / MLA / BibTeX)...").clicked() {
                                open_cite_clicked = true;
                                ui.close();
                            }
                            if ui.button("Customize Highlight Color Legend...").clicked() {
                                self.legend_dialog.open = true;
                                ui.close();
                            }
                            ui.separator();
                            ui.label(RichText::new("OCR & Audio").size(11.0).strong().color(pal.accent_soft));
                            if ui.button("OCR Scanned Page (Windows OCR)").clicked() {
                                let tab = &self.tabs[self.active_tab];
                                self.ocr_dialog.open = true;
                                self.ocr_dialog.loading = true;
                                self.ocr_dialog.page_index = tab.current_page;
                                cmd_to_send = Some(WorkerCmd::RunOcrPage {
                                    doc_id: tab.id,
                                    page_index: tab.current_page,
                                });
                                ui.close();
                            }
                            let speaking = self.audio.is_speaking();
                            let def_voice = audio::voice_by_id(&self.config.default_voice_id);
                            if ui
                                .button(if speaking {
                                    "Stop Reading Aloud"
                                } else {
                                    "Read Page Aloud (Default Voice)"
                                })
                                .on_hover_text(format!("Default voice: {}", def_voice.display_label()))
                                .clicked()
                            {
                                if speaking {
                                    self.audio.stop_tts();
                                } else {
                                    let tab = &self.tabs[self.active_tab];
                                    cmd_to_send = Some(WorkerCmd::ReadAloudPage {
                                        doc_id: tab.id,
                                        page_index: tab.current_page,
                                    });
                                }
                                ui.close();
                            }
                            if ui
                                .button(format!("Voices & Accents ({})...", def_voice.name))
                                .on_hover_text("Choose accent voices (Salman, Rajesh, Oliver, Liam...) & set Default Voice")
                                .clicked()
                            {
                                self.voice_dialog.open = true;
                                ui.close();
                            }
                            if ui
                                .button("Pin Voice Note (Record Audio)")
                                .on_hover_text("Click anywhere on a PDF page to record and pin a voice note")
                                .clicked()
                            {
                                self.annotate_dock_open = true;
                                self.active_tool = ActiveTool::VoiceNote;
                                ui.close();
                            }
                            ui.separator();
                            ui.label(RichText::new("Extract, Measure & Compare").size(11.0).strong().color(pal.accent_soft));
                            if ui.button("Table → CSV / Excel Extractor").clicked() {
                                self.active_tool = ActiveTool::TableExtract;
                                ui.close();
                            }
                            if ui.button("Blueprint Distance Measure").clicked() {
                                self.active_tool = ActiveTool::Measure;
                                ui.close();
                            }
                            if ui.button("Snapshot Crop (250 DPI -> Clipboard)").clicked() {
                                self.active_tool = ActiveTool::Snapshot;
                                ui.close();
                            }
                            if ui.button("Visual PDF Diff (Compare v1 vs v2)...").clicked() {
                                self.diff_dialog.open = true;
                                ui.close();
                            }
                            ui.separator();
                            ui.label(RichText::new("Security, Optimize & Batch").size(11.0).strong().color(pal.accent_soft));
                            if ui.button("True Redact Tool (Drag to Mark)").clicked() {
                                self.active_tool = ActiveTool::Redact;
                                ui.close();
                            }
                            if ui.button("Security (Password / Flatten / Strip Meta)...").clicked() {
                                self.security_dialog.open = true;
                                ui.close();
                            }
                            if ui.button("Compress PDF Size...").clicked() {
                                self.compress_dialog.open = true;
                                ui.close();
                            }
                            if ui.button("Export to PNG / JPEG / TXT...").clicked() {
                                self.export_dialog.open = true;
                                ui.close();
                            }
                            if ui.button("Batch Studio (Multi-File Queue)...").clicked() {
                                self.batch_dialog.open = true;
                                ui.close();
                            }
                            if ui.button("Images → PDF...").clicked() {
                                images_to_pdf_clicked = true;
                                ui.close();
                            }
                            if ui.button("Font & Link Audit / Win11 Unblock...").clicked() {
                                let doc_id = self.tabs[self.active_tab].id;
                                self.audit_dialog.open = true;
                                self.audit_dialog.loading = true;
                                cmd_to_send = Some(WorkerCmd::AuditDocument { doc_id });
                                ui.close();
                            }
                            if ui.button("Document Info & Word Stats...").clicked() {
                                self.show_info_modal = true;
                                let tab = &self.tabs[self.active_tab];
                                if tab.stats.is_none() {
                                    compute_stats_doc = Some(tab.id);
                                }
                                ui.close();
                            }
                            ui.separator();
                            if ui
                                .button(format!("Check for Updates (v{})...", updater::CURRENT_VERSION))
                                .on_hover_text("Check for and install the latest version of Rust PDF")
                                .clicked()
                            {
                                self.update_dialog.open = true;
                                ui.close();
                            }
                        });

                        // Right side: 4 Clean Animated Icon Mode Toggles
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;

                            if icons::animated_icon_pill(
                                ui,
                                "mode_present",
                                Icon::Present,
                                "Present",
                                self.slideshow_mode,
                                pal.accent,
                            )
                            .on_hover_text("Presenter Slideshow Mode (F5)")
                            .clicked()
                            {
                                toggle_slideshow_clicked = true;
                            }

                            if icons::animated_icon_pill(
                                ui,
                                "mode_study",
                                Icon::Study,
                                "Study",
                                self.study_dock.open,
                                pal.accent,
                            )
                            .on_hover_text("Open Study Dock: Translate, Cornell Notes, Flashcards & Dictionary")
                            .clicked()
                            {
                                self.study_dock.open = !self.study_dock.open;
                            }

                            let search_open = self.tabs[self.active_tab].search_open;
                            if icons::animated_icon_pill(
                                ui,
                                "mode_find",
                                Icon::Search,
                                "Find",
                                search_open,
                                pal.accent,
                            )
                            .on_hover_text("Find text or Regex (Ctrl+F)")
                            .clicked()
                            {
                                let tab = &mut self.tabs[self.active_tab];
                                tab.search_open = !tab.search_open;
                                if tab.search_open {
                                    tab.focus_search_input = true;
                                }
                            }

                            if icons::animated_icon_pill(
                                ui,
                                "mode_annotate",
                                Icon::Pen,
                                "Annotate",
                                self.annotate_dock_open,
                                pal.accent,
                            )
                            .on_hover_text("Toggle Floating Annotate & Pro Pen Dock (A)")
                            .clicked()
                            {
                                self.annotate_dock_open = !self.annotate_dock_open;
                            }
                        });
                    });
                });
        }

        if open_clicked {
            self.open_file_dialog();
        }
        if save_clicked {
            self.save_active_doc(false);
        }
        if save_as_clicked {
            self.save_active_doc(true);
        }
        if print_clicked {
            self.start_native_print();
        }
        if toggle_slideshow_clicked {
            self.toggle_slideshow(&ctx);
        }
        if insert_image_clicked {
            self.insert_image_from_disk();
        }
        if open_cite_clicked {
            self.open_citation_dialog();
        }
        if extract_imgs_clicked {
            if let Some(tab) = self.tabs.get(self.active_tab) {
                if let Some(dest_dir) = rfd::FileDialog::new()
                    .set_title("Choose Output Folder for Extracted Embedded Images")
                    .pick_folder()
                {
                    let _ = self.engine.tx.send(WorkerCmd::ExtractEmbeddedImages {
                        doc_id: tab.id,
                        dest_dir,
                    });
                    self.show_toast("Extracting embedded images...");
                }
            }
        }
        if images_to_pdf_clicked {
            self.start_images_to_pdf();
        }
        if let Some(d) = zoom_delta {
            self.adjust_zoom(d);
        }
        if let Some(mode) = set_zoom_mode {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.zoom_mode = mode;
                tab.invalidate_renders();
            }
        }
        if let Some(mode) = set_view_mode {
            self.config.view_mode = mode;
            self.config.save();
        }
        if let Some(pt) = set_paper_theme {
            self.config.paper_theme = pt;
            self.config.save();
            for tab in &mut self.tabs {
                tab.invalidate_renders();
                tab.in_flight_thumbs.clear();
            }
        }
        if let Some(doc_id) = compute_stats_doc {
            let _ = self.engine.tx.send(WorkerCmd::ComputeStats { doc_id });
        }
        if let Some(cmd) = cmd_to_send {
            let _ = self.engine.tx.send(cmd);
        }
    }

    /// Floating Figma / GoodNotes-style Studio Annotate & Pro Pen Pill (auto-hides when reading!)
    fn render_floating_annotate_dock(&mut self, ctx: &egui::Context) {
        if !self.annotate_dock_open || self.tabs.is_empty() {
            return;
        }
        let pal = self.config.theme.palette();
        let mut insert_img = false;

        egui::Area::new(egui::Id::unique("floating_annotate_dock"))
            .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -34.0))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(pal.card_bg.gamma_multiply(0.97))
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 5.0;
                            // Row 1: Primary Annotation Tools
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;

                                for (label, tool, tip) in [
                                    ("Select", ActiveTool::Select, "Select text, click links & voice notes, drag/resize annotations"),
                                    ("Highlight", ActiveTool::Highlight, "Drag over text to highlight"),
                                    ("Underline", ActiveTool::Underline, "Drag over text to underline"),
                                    ("Strike", ActiveTool::Strikeout, "Drag over text to strikethrough"),
                                    ("Pen", ActiveTool::Ink, "Pro Pen Studio (choose Ballpoint, Fountain, Marker, Hi-Pen, or Pencil below)"),
                                    ("Tape", ActiveTool::StudyTape, "Active Recall Study Tape — cover formulas/answers & click to peek!"),
                                    ("Voice", ActiveTool::VoiceNote, "Click anywhere on page to record & pin a Voice Note"),
                                    ("Text", ActiveTool::TextBox, "Place text box"),
                                    ("Note", ActiveTool::StickyNote, "Place sticky note"),
                                    ("Rect", ActiveTool::Shape(ShapeKind::Rectangle), "Draw rectangle"),
                                    ("Arrow", ActiveTool::Shape(ShapeKind::Arrow), "Draw arrow"),
                                ] {
                                    if studio_pill_btn(ui, label, self.active_tool == tool)
                                        .on_hover_text(tip)
                                        .clicked()
                                    {
                                        self.active_tool = tool;
                                    }
                                }

                                if studio_pill_btn(
                                    ui,
                                    "Img",
                                    matches!(self.active_tool, ActiveTool::PlaceImage { .. }),
                                )
                                .on_hover_text("Insert image (or press Ctrl+V to paste screenshot)")
                                .clicked()
                                {
                                    insert_img = true;
                                }
                                if studio_pill_btn(
                                    ui,
                                    "QR",
                                    self.qr_dialog.open
                                        || matches!(self.active_tool, ActiveTool::PlaceQr { .. }),
                                )
                                .on_hover_text("Generate & place vector QR stamp")
                                .clicked()
                                {
                                    self.qr_dialog.open = true;
                                }

                                // Active Recall Study Tape quick reveal/hide toggle if tapes exist!
                                let tab = &mut self.tabs[self.active_tab];
                                let has_tapes = tab
                                    .annotations
                                    .iter()
                                    .any(|a| matches!(a, AnnotationItem::StudyTape { .. }));
                                if has_tapes {
                                    ui.separator();
                                    let any_hidden = tab.annotations.iter().any(|a| {
                                        matches!(a, AnnotationItem::StudyTape { revealed: false, .. })
                                    });
                                    let lbl = if any_hidden { "Peek All" } else { "Hide All" };
                                    if ui
                                        .small_button(lbl)
                                        .on_hover_text("Toggle all Active Recall study tapes")
                                        .clicked()
                                    {
                                        for a in &mut tab.annotations {
                                            if let AnnotationItem::StudyTape { revealed, .. } = a {
                                                *revealed = any_hidden;
                                            }
                                        }
                                    }
                                }

                                ui.separator();
                                if ui
                                    .add_enabled(
                                        !tab.annotations.is_empty(),
                                        egui::Button::new("Undo").small(),
                                    )
                                    .on_hover_text("Undo (Ctrl+Z)")
                                    .clicked()
                                {
                                    if let Some(item) = tab.annotations.pop() {
                                        tab.redo_stack.push(item);
                                        tab.selected_annot = None;
                                    }
                                }
                                if ui
                                    .add_enabled(
                                        !tab.redo_stack.is_empty(),
                                        egui::Button::new("Redo").small(),
                                    )
                                    .on_hover_text("Redo (Ctrl+Y)")
                                    .clicked()
                                {
                                    if let Some(item) = tab.redo_stack.pop() {
                                        tab.annotations.push(item);
                                    }
                                }
                                if ui
                                    .small_button("×")
                                    .on_hover_text("Hide Annotate Dock (A)")
                                    .clicked()
                                {
                                    self.annotate_dock_open = false;
                                }
                            });

                            // Row 2: Study Tape Styles (when Tape is active) OR Pro Pen Types + Colors + Width & Opacity!
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                if matches!(self.active_tool, ActiveTool::StudyTape) {
                                    ui.label(
                                        RichText::new("Tape:")
                                            .size(11.0)
                                            .strong()
                                            .color(pal.accent_soft),
                                    );
                                    for &ts in TapeStyle::ALL {
                                        let active = self.tape_style == ts;
                                        if studio_pill_btn(ui, ts.label(), active)
                                            .on_hover_text(format!("{} study tape style", ts.label()))
                                            .clicked()
                                        {
                                            self.tape_style = ts;
                                        }
                                    }
                                } else {
                                    for &pk in PenKind::ALL {
                                        let active = matches!(self.active_tool, ActiveTool::Ink)
                                            && self.pen_kind == pk;
                                        if studio_pill_btn(ui, pk.label(), active)
                                            .on_hover_text(format!("Switch to {} pen", pk.label()))
                                            .clicked()
                                        {
                                            self.active_tool = ActiveTool::Ink;
                                            self.pen_kind = pk;
                                            self.annot_stroke_width = pk.default_width();
                                            self.pen_opacity = pk.default_opacity() as f32 / 255.0;
                                        }
                                    }
                                }

                                ui.separator();

                                // 10 rich color swatches + full custom RGB color wheel!
                                let legend = self.config.color_legend.clone();
                                for (rgb, tip) in [
                                    ([20, 20, 24], "Ink Black"),
                                    ([30, 58, 138], "Navy"),
                                    ([220, 38, 38], "Crimson"),
                                    ([249, 115, 22], legend.orange.as_str()),
                                    ([250, 204, 21], legend.yellow.as_str()),
                                    ([34, 197, 94], legend.green.as_str()),
                                    ([56, 189, 248], legend.cyan.as_str()),
                                    ([168, 85, 247], "Violet"),
                                    ([244, 63, 94], legend.pink.as_str()),
                                    ([255, 255, 255], "White"),
                                ] {
                                    let active = self.annot_color[0..3] == rgb;
                                    let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                                    let (r, resp) =
                                        ui.allocate_exact_size(Vec2::splat(15.0), Sense::click());
                                    ui.painter().circle_filled(r.center(), 6.0, col);
                                    if active {
                                        ui.painter().circle_stroke(
                                            r.center(),
                                            7.3,
                                            Stroke::new(1.8, pal.accent_soft),
                                        );
                                    }
                                    if resp.on_hover_text(tip).clicked() {
                                        self.annot_color = [
                                            rgb[0],
                                            rgb[1],
                                            rgb[2],
                                            (self.pen_opacity * 255.0).round() as u8,
                                        ];
                                    }
                                }

                                let mut custom_rgb = [
                                    self.annot_color[0],
                                    self.annot_color[1],
                                    self.annot_color[2],
                                ];
                                if ui
                                    .color_edit_button_srgb(&mut custom_rgb)
                                    .on_hover_text("Pick any custom color")
                                    .changed()
                                {
                                    self.annot_color = [
                                        custom_rgb[0],
                                        custom_rgb[1],
                                        custom_rgb[2],
                                        (self.pen_opacity * 255.0).round() as u8,
                                    ];
                                }

                                ui.separator();

                                // Live Width preview dot + slider (1..=28 pt)
                                let alpha_u8 = (self.pen_opacity * 255.0).round().clamp(25.0, 255.0) as u8;
                                let (prev_r, _) =
                                    ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                                let dot_rad = (self.annot_stroke_width * 0.34).clamp(1.8, 8.5);
                                ui.painter().circle_filled(
                                    prev_r.center(),
                                    dot_rad,
                                    Color32::from_rgba_unmultiplied(
                                        self.annot_color[0],
                                        self.annot_color[1],
                                        self.annot_color[2],
                                        alpha_u8,
                                    ),
                                );
                                ui.label(RichText::new("W:").size(11.0).color(ui.visuals().weak_text_color()));
                                ui.add(
                                    egui::Slider::new(&mut self.annot_stroke_width, 1.0..=28.0)
                                        .show_value(true)
                                        .max_decimals(1)
                                        .clamping(egui::SliderClamping::Always),
                                );

                                // Live Opacity slider (10%..=100%)
                                ui.label(RichText::new("Op:").size(11.0).color(ui.visuals().weak_text_color()));
                                let mut op_pct = (self.pen_opacity * 100.0).round() as u8;
                                if ui
                                    .add(
                                        egui::Slider::new(&mut op_pct, 10..=100)
                                            .suffix("%")
                                            .clamping(egui::SliderClamping::Always),
                                    )
                                    .changed()
                                {
                                    self.pen_opacity = op_pct as f32 / 100.0;
                                    self.annot_color[3] =
                                        (self.pen_opacity * 255.0).round().clamp(25.0, 255.0) as u8;
                                }
                            });
                        });
                    });
            });

        if insert_img {
            self.insert_image_from_disk();
        }
    }

    fn render_search_bar(&mut self, ui: &mut egui::Ui) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        if !tab.search_open {
            return;
        }
        let bg = self.config.theme.palette().search_bar;

        let mut run_search = false;
        let mut step_hit: i32 = 0;
        let mut close_search = false;
        let mut redact_all_hits: Option<(u64, Vec<(usize, [f32; 4])>)> = None;

        egui::Panel::top("search_bar")
            .exact_size(38.0)
            .frame(Frame::new().fill(bg).inner_margin(Margin::symmetric(12, 5)))
            .show(ui, |ui| {
                let tab = &mut self.tabs[self.active_tab];
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new("Find:").size(12.2).strong());
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut tab.search_query)
                            .desired_width(210.0)
                            .hint_text(if tab.search_regex {
                                "Regex pattern..."
                            } else {
                                "Search document text..."
                            }),
                    );
                    if tab.focus_search_input {
                        resp.request_focus();
                        tab.focus_search_input = false;
                    }
                    if resp.changed() {
                        run_search = true;
                    }
                    if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        step_hit = if ui.input(|i| i.modifiers.shift) {
                            -1
                        } else {
                            1
                        };
                    }
                    if ui
                        .checkbox(&mut tab.search_case_sensitive, "Aa")
                        .on_hover_text("Match case")
                        .changed()
                    {
                        run_search = true;
                    }
                    if ui
                        .checkbox(&mut tab.search_regex, ".*")
                        .on_hover_text("Use Regular Expression search")
                        .changed()
                    {
                        run_search = true;
                    }
                    if tab.search_regex {
                        for (lbl, pat) in [
                            ("Email", r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}"),
                            ("Phone", r"\+?\d[\d\s\-()]{7,}\d"),
                            ("Date", r"\b\d{1,4}[-/]\d{1,2}[-/]\d{2,4}\b"),
                            ("URL", r"https?://[^\s]+"),
                        ] {
                            if ui.small_button(lbl).clicked() {
                                tab.search_query = pat.to_string();
                                run_search = true;
                            }
                        }
                    }

                    if tab.searching {
                        ui.spinner();
                    } else if !tab.search_query.trim().is_empty() {
                        let count = tab.search_hits.len();
                        let label = if count == 0 {
                            "No matches".to_string()
                        } else {
                            format!("{} / {}", tab.active_hit + 1, count)
                        };
                        ui.label(RichText::new(label).size(12.0).color(if count == 0 {
                            ui.visuals().hyperlink_color
                        } else {
                            ui.visuals().weak_text_color()
                        }));
                    }

                    let has_hits = !tab.search_hits.is_empty();
                    if ui
                        .add_enabled(has_hits, toolbar_icon_btn("Prev"))
                        .clicked()
                    {
                        step_hit = -1;
                    }
                    if ui
                        .add_enabled(has_hits, toolbar_icon_btn("Next"))
                        .clicked()
                    {
                        step_hit = 1;
                    }
                    if has_hits && ui.small_button("Sidebar").clicked() {
                        self.config.show_sidebar = true;
                        self.sidebar_tab = SidebarTab::Search;
                    }
                    if has_hits
                        && ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("Redact All ({})", tab.search_hits.len()))
                                        .size(11.5)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(220, 38, 38))
                                .corner_radius(CornerRadius::same(5)),
                            )
                            .on_hover_text("Permanently redact every matched occurrence across the PDF")
                            .clicked()
                    {
                        let mut reds = Vec::new();
                        for hit in &tab.search_hits {
                            for &r in &hit.rects {
                                reds.push((hit.page_index, r));
                            }
                        }
                        if !reds.is_empty() {
                            redact_all_hits = Some((tab.id, reds));
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("×").clicked() {
                            close_search = true;
                        }
                    });
                });
            });

        if let Some((doc_id, redactions)) = redact_all_hits {
            let cnt = redactions.len();
            let _ = self.engine.tx.send(WorkerCmd::ApplyRedactions {
                doc_id,
                redactions,
            });
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.search_hits.clear();
            }
            self.show_toast(format!("Permanently redacted {cnt} match region(s)"));
        }

        if run_search {
            self.trigger_search();
        }
        if step_hit != 0 {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                if !tab.search_hits.is_empty() {
                    let n = tab.search_hits.len() as isize;
                    let next =
                        (tab.active_hit as isize + step_hit as isize).rem_euclid(n) as usize;
                    tab.active_hit = next;
                    let page = tab.search_hits[next].page_index;
                    tab.jump_to_page(page);
                }
            }
        }
        if close_search {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.search_open = false;
                tab.search_hits.clear();
            }
        }
    }

    fn render_sidebar(&mut self, ui: &mut egui::Ui) {
        if self.tabs.is_empty() {
            return;
        }
        let pal = self.config.theme.palette();

        // Slim Left Activity Rail (56px) — crisp GPU vector icons + smooth animated active indicator
        egui::Panel::left("activity_rail")
            .exact_size(56.0)
            .frame(
                Frame::new()
                    .fill(pal.tab_bar)
                    .stroke(Stroke::new(1.0, pal.border.gamma_multiply(0.75)))
                    .inner_margin(Margin::symmetric(5, 10)),
            )
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for (tab_kind, icon, label, tip) in [
                        (SidebarTab::Thumbnails, Icon::Pages, "Pages", "Page Thumbnails (Ctrl/Shift+Click to multi-select)"),
                        (SidebarTab::Outline, Icon::Outline, "TOC", "Table of Contents"),
                        (SidebarTab::Notes, Icon::Notes, "Notes", "Highlights & Study Notes Hub (Markdown Export)"),
                        (SidebarTab::Bookmarks, Icon::Bookmark, "Marks", "Saved Bookmarks"),
                        (SidebarTab::Search, Icon::Search, "Find", "Document Search Results"),
                    ] {
                        let active = self.config.show_sidebar && self.sidebar_tab == tab_kind;
                        if icons::animated_rail_btn(ui, label, icon, label, active, pal.accent)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            if active {
                                self.config.show_sidebar = false;
                            } else {
                                self.sidebar_tab = tab_kind;
                                self.config.show_sidebar = true;
                            }
                            self.config.save();
                        }
                    }

                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);

                    if icons::animated_rail_btn(
                        ui,
                        "Library",
                        Icon::FolderSearch,
                        "Library",
                        self.folder_search_dialog.open,
                        pal.accent,
                    )
                    .on_hover_text("Search All PDFs in Course Folder")
                    .clicked()
                    {
                        self.folder_search_dialog.open = true;
                    }
                });
            });

        if !self.config.show_sidebar {
            return;
        }

        let bg = pal.sidebar;
        let paper_theme = self.config.paper_theme;
        let mut add_bm: Option<(PathBuf, usize, String)> = None;
        let mut del_bm: Option<(PathBuf, usize)> = None;
        let mut run_sidebar_search = false;
        let mut batch_cmd: Option<WorkerCmd> = None;
        let mut toast_msg: Option<String> = None;

        egui::Panel::left("sidebar")
            .default_size(230.0)
            .size_range(185.0..=360.0)
            .frame(
                Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0, pal.border.gamma_multiply(0.75)))
                    .inner_margin(Margin::same(10)),
            )
            .show(ui, |ui| {
                // Clean drawer header
                let header = match self.sidebar_tab {
                    SidebarTab::Thumbnails => "Pages",
                    SidebarTab::Outline => "Table of Contents",
                    SidebarTab::Notes => "Highlights & Notes",
                    SidebarTab::Bookmarks => "Saved Bookmarks",
                    SidebarTab::Search => "Search Results",
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(header).size(13.0).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new(RichText::new("×").size(13.0)).frame(false))
                            .on_hover_text("Collapse panel")
                            .clicked()
                        {
                            self.config.show_sidebar = false;
                            self.config.save();
                        }
                    });
                });
                ui.separator();

                let tab = &mut self.tabs[self.active_tab];
                if tab.loading {
                    ui.centered_and_justified(|ui| {
                        ui.spinner();
                    });
                    return;
                }

                match self.sidebar_tab {
                    SidebarTab::Thumbnails => {
                        let page_count = tab.pages.len();
                        let avail_w = (ui.available_width() - 16.0).max(100.0);

                        if !tab.selected_pages.is_empty() {
                            let sel_cnt = tab.selected_pages.len();
                            Frame::new()
                                .fill(pal.card_row_bg)
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(6, 5))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("{sel_cnt} page(s) selected"))
                                            .size(11.5)
                                            .strong()
                                            .color(pal.accent_soft),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        if ui.small_button("Rot CW").clicked() {
                                            let mut pages: Vec<usize> =
                                                tab.selected_pages.iter().copied().collect();
                                            pages.sort_unstable();
                                            batch_cmd = Some(WorkerCmd::RotatePagesBatch {
                                                doc_id: tab.id,
                                                pages,
                                                clockwise: true,
                                            });
                                        }
                                        if ui.small_button("Extract").clicked() {
                                            let mut pages: Vec<usize> =
                                                tab.selected_pages.iter().copied().collect();
                                            pages.sort_unstable();
                                            if let Some(dest) = rfd::FileDialog::new()
                                                .set_title("Save Extracted Pages")
                                                .set_file_name("selected_pages.pdf")
                                                .add_filter("PDF Document", &["pdf"])
                                                .save_file()
                                            {
                                                batch_cmd = Some(WorkerCmd::ExtractPages {
                                                    doc_id: tab.id,
                                                    pages,
                                                    dest_path: dest,
                                                });
                                            }
                                        }
                                        if sel_cnt < page_count && ui.small_button("Delete").clicked() {
                                            let mut pages: Vec<usize> =
                                                tab.selected_pages.iter().copied().collect();
                                            pages.sort_unstable();
                                            tab.selected_pages.clear();
                                            batch_cmd = Some(WorkerCmd::DeletePagesBatch {
                                                doc_id: tab.id,
                                                pages,
                                            });
                                        }
                                        if ui.small_button("Clear").clicked() {
                                            tab.selected_pages.clear();
                                        }
                                    });
                                });
                            ui.add_space(4.0);
                        } else if page_count > 1 {
                            ui.label(
                                RichText::new("Tip: Ctrl/Shift+Click to multi-select pages")
                                    .size(10.5)
                                    .color(ui.visuals().weak_text_color()),
                            );
                        }

                        ScrollArea::vertical()
                            .id_salt(("thumbs", tab.id))
                            .auto_shrink([false, false])
                            .show_viewport(ui, |ui, viewport| {
                                let mut cursor_y = 0.0f32;
                                for p in 0..page_count {
                                    let sz = tab.rotated_size_pt(p);
                                    let aspect = (sz.y / sz.x.max(1.0)).clamp(0.4, 2.5);
                                    let thumb_w = avail_w.min(168.0);
                                    let thumb_h = (thumb_w * aspect).clamp(60.0, 260.0);
                                    let slot_h = thumb_h + 28.0;

                                    let visible = cursor_y + slot_h >= viewport.min.y - 200.0
                                        && cursor_y <= viewport.max.y + 200.0;

                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(avail_w, slot_h),
                                        Sense::click(),
                                    );
                                    cursor_y += slot_h + ui.spacing().item_spacing.y;

                                    if !visible {
                                        continue;
                                    }

                                    let is_cur = p == tab.current_page;
                                    let is_sel = tab.selected_pages.contains(&p);
                                    let img_rect = Rect::from_center_size(
                                        Pos2::new(rect.center().x, rect.min.y + thumb_h * 0.5 + 4.0),
                                        Vec2::new(thumb_w, thumb_h),
                                    );

                                    let needs_render = match tab.thumb_cache.get(&p) {
                                        Some(c) => {
                                            c.rotation_steps != tab.rotation_steps
                                                || c.paper_theme != paper_theme
                                        }
                                        None => true,
                                    };
                                    if needs_render && !tab.in_flight_thumbs.contains(&p) {
                                        tab.in_flight_thumbs.insert(p);
                                        let _ = self.engine.tx.send(WorkerCmd::RenderPage {
                                            doc_id: tab.id,
                                            page_index: p,
                                            width_px: THUMB_WIDTH_PX,
                                            rotation_steps: tab.rotation_steps,
                                            paper_theme,
                                            is_thumbnail: true,
                                        });
                                    }

                                    let painter = ui.painter();
                                    painter.rect_filled(
                                        img_rect,
                                        CornerRadius::same(4),
                                        paper_placeholder_color(paper_theme),
                                    );

                                    if let Some(cached) = tab.thumb_cache.get_mut(&p) {
                                        tab.lru_clock += 1;
                                        cached.last_used = tab.lru_clock;
                                        painter.image(
                                            cached.handle.id(),
                                            img_rect,
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                    }

                                    if is_sel {
                                        painter.rect_filled(
                                            img_rect,
                                            CornerRadius::same(4),
                                            Color32::from_rgba_unmultiplied(59, 130, 246, 52),
                                        );
                                    }

                                    let stroke = if is_sel {
                                        Stroke::new(2.4, Color32::from_rgb(59, 130, 246))
                                    } else if is_cur {
                                        Stroke::new(2.2, pal.accent)
                                    } else if resp.hovered() {
                                        Stroke::new(1.2, pal.accent_soft.gamma_multiply(0.75))
                                    } else {
                                        Stroke::new(1.0, Color32::from_black_alpha(45))
                                    };
                                    painter.rect_stroke(
                                        img_rect,
                                        CornerRadius::same(4),
                                        stroke,
                                        egui::StrokeKind::Outside,
                                    );

                                    if is_sel {
                                        let badge = Rect::from_min_size(
                                            img_rect.min + Vec2::new(5.0, 5.0),
                                            Vec2::new(18.0, 18.0),
                                        );
                                        painter.rect_filled(
                                            badge,
                                            CornerRadius::same(4),
                                            Color32::from_rgb(37, 99, 235),
                                        );
                                        painter.text(
                                            badge.center(),
                                            egui::Align2::CENTER_CENTER,
                                            "v",
                                            FontId::proportional(11.0),
                                            Color32::WHITE,
                                        );
                                    }

                                    painter.text(
                                        Pos2::new(rect.center().x, img_rect.max.y + 12.0),
                                        egui::Align2::CENTER_CENTER,
                                        format!("{}", p + 1),
                                        FontId::proportional(11.5),
                                        if is_cur {
                                            pal.accent_soft
                                        } else {
                                            ui.visuals().weak_text_color()
                                        },
                                    );

                                    if resp.clicked() {
                                        let mods = ui.input(|i| i.modifiers);
                                        if mods.command {
                                            if !tab.selected_pages.remove(&p) {
                                                tab.selected_pages.insert(p);
                                            }
                                            tab.last_select_anchor = Some(p);
                                        } else if mods.shift {
                                            let anchor =
                                                tab.last_select_anchor.unwrap_or(tab.current_page);
                                            let lo = anchor.min(p);
                                            let hi = anchor.max(p);
                                            for k in lo..=hi {
                                                tab.selected_pages.insert(k);
                                            }
                                        } else {
                                            tab.selected_pages.clear();
                                            tab.last_select_anchor = Some(p);
                                            tab.jump_to_page(p);
                                        }
                                    }
                                }
                            });
                    }
                    SidebarTab::Notes => {
                        let legend = self.config.color_legend.clone();
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if ui
                                .selectable_label(self.notes_color_filter.is_none(), "All")
                                .clicked()
                            {
                                self.notes_color_filter = None;
                            }
                            for tag in [
                                legend.yellow.as_str(),
                                legend.green.as_str(),
                                legend.pink.as_str(),
                                "Note",
                            ] {
                                let active = self.notes_color_filter.as_deref() == Some(tag);
                                if ui.selectable_label(active, tag).clicked() {
                                    self.notes_color_filter = Some(tag.to_string());
                                }
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("Copy MD").clicked() {
                                let md = v4_tools::export_notes_markdown(
                                    &tab.title,
                                    &tab.annotations,
                                    &legend,
                                );
                                if let Ok(mut cb) = arboard::Clipboard::new() {
                                    let _ = cb.set_text(md);
                                    toast_msg =
                                        Some("Copied study notes as Markdown to clipboard!".into());
                                }
                            }
                            if ui.small_button("Export .md").clicked() {
                                let md = v4_tools::export_notes_markdown(
                                    &tab.title,
                                    &tab.annotations,
                                    &legend,
                                );
                                let stem = tab
                                    .path
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("notes");
                                if let Some(dest) = rfd::FileDialog::new()
                                    .set_title("Export Study Notes as Markdown")
                                    .set_file_name(format!("{stem}_notes.md"))
                                    .add_filter("Markdown", &["md"])
                                    .save_file()
                                {
                                    match std::fs::write(&dest, md) {
                                        Ok(()) => {
                                            toast_msg = Some(format!(
                                                "Exported notes to {}",
                                                dest.display()
                                            ));
                                        }
                                        Err(e) => {
                                            toast_msg = Some(format!("Export failed: {e}"));
                                        }
                                    }
                                }
                            }
                            if ui
                                .small_button("Legend")
                                .on_hover_text("Customize highlight color meanings")
                                .clicked()
                            {
                                self.legend_dialog.open = true;
                            }
                        });
                        ui.add_space(4.0);

                        let mut note_rows: Vec<(usize, usize, String, Color32, String)> =
                            Vec::new();
                        for (idx, ann) in tab.annotations.iter().enumerate() {
                            match ann {
                                AnnotationItem::Highlight {
                                    page_index,
                                    color,
                                    quote,
                                    ..
                                } => {
                                    let tag = legend.label_for_rgba(*color).to_string();
                                    let txt = if quote.trim().is_empty() {
                                        "(Highlighted passage)".to_string()
                                    } else {
                                        quote.trim().to_string()
                                    };
                                    note_rows.push((
                                        *page_index,
                                        idx,
                                        tag,
                                        Color32::from_rgb(color[0], color[1], color[2]),
                                        txt,
                                    ));
                                }
                                AnnotationItem::Underline {
                                    page_index,
                                    color,
                                    quote,
                                    ..
                                } => {
                                    let txt = if quote.trim().is_empty() {
                                        "(Underlined passage)".to_string()
                                    } else {
                                        quote.trim().to_string()
                                    };
                                    note_rows.push((
                                        *page_index,
                                        idx,
                                        "Underline".to_string(),
                                        Color32::from_rgb(color[0], color[1], color[2]),
                                        txt,
                                    ));
                                }
                                AnnotationItem::Strikeout {
                                    page_index,
                                    color,
                                    quote,
                                    ..
                                } => {
                                    let txt = if quote.trim().is_empty() {
                                        "(Struck passage)".to_string()
                                    } else {
                                        quote.trim().to_string()
                                    };
                                    note_rows.push((
                                        *page_index,
                                        idx,
                                        "Strike".to_string(),
                                        Color32::from_rgb(color[0], color[1], color[2]),
                                        txt,
                                    ));
                                }
                                AnnotationItem::StickyNote {
                                    page_index,
                                    text,
                                    color,
                                    ..
                                } => {
                                    note_rows.push((
                                        *page_index,
                                        idx,
                                        "Note".to_string(),
                                        Color32::from_rgb(color[0], color[1], color[2]),
                                        text.clone(),
                                    ));
                                }
                                AnnotationItem::FreeText {
                                    page_index,
                                    text,
                                    color,
                                    ..
                                } => {
                                    note_rows.push((
                                        *page_index,
                                        idx,
                                        "Note".to_string(),
                                        Color32::from_rgb(color[0], color[1], color[2]),
                                        text.clone(),
                                    ));
                                }
                                AnnotationItem::VoiceNote {
                                    page_index,
                                    label,
                                    duration_secs,
                                    color,
                                    ..
                                } => {
                                    note_rows.push((
                                        *page_index,
                                        idx,
                                        "Voice".to_string(),
                                        Color32::from_rgb(color[0], color[1], color[2]),
                                        format!("{} ({:.0}s) — click to play", label, duration_secs),
                                    ));
                                }
                                _ => {}
                            }
                        }

                        if let Some(f) = &self.notes_color_filter {
                            note_rows.retain(|(_, _, tag, _, _)| tag == f);
                        }

                        if note_rows.is_empty() {
                            ui.add_space(12.0);
                            ui.label(
                                RichText::new(
                                    "No highlights or notes yet. Select text to highlight or add sticky notes — they appear here ready for 1-click Markdown export!",
                                )
                                .size(11.8)
                                .color(ui.visuals().weak_text_color()),
                            );
                        } else {
                            let mut jump_to: Option<(usize, usize)> = None;
                            ScrollArea::vertical()
                                .id_salt(("notes_hub", tab.id))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for (p, ann_idx, tag, col, text) in note_rows {
                                        let card = Frame::new()
                                            .fill(pal.card_row_bg)
                                            .corner_radius(CornerRadius::same(6))
                                            .inner_margin(Margin::symmetric(8, 6));
                                        let r = card
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    let (dot, _) = ui.allocate_exact_size(
                                                        Vec2::splat(10.0),
                                                        Sense::hover(),
                                                    );
                                                    ui.painter().circle_filled(
                                                        dot.center(),
                                                        4.5,
                                                        col,
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "p.{} · {tag}",
                                                            p + 1
                                                        ))
                                                        .size(11.0)
                                                        .strong()
                                                        .color(pal.accent_soft),
                                                    );
                                                });
                                                ui.label(
                                                    RichText::new(truncate_middle(&text, 110))
                                                        .size(11.8),
                                                );
                                            })
                                            .response
                                            .interact(Sense::click());
                                        if r.clicked() {
                                            jump_to = Some((p, ann_idx));
                                        }
                                        ui.add_space(4.0);
                                    }
                                });
                            if let Some((p, ann_idx)) = jump_to {
                                tab.selected_annot = Some(ann_idx);
                                tab.jump_to_page(p);
                                if let Some(AnnotationItem::VoiceNote { audio_path, .. }) =
                                    tab.annotations.get(ann_idx)
                                {
                                    let _ = self.audio.toggle_voice_note(audio_path);
                                }
                            }
                        }
                    }
                    SidebarTab::Outline => {
                        if tab.outline.is_empty() {
                            ui.add_space(20.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("No table of contents in this PDF")
                                        .size(12.5)
                                        .color(ui.visuals().weak_text_color()),
                                );
                            });
                        } else {
                            let mut target_page: Option<usize> = None;
                            ScrollArea::vertical()
                                .id_salt(("outline", tab.id))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for item in &tab.outline {
                                        ui.horizontal(|ui| {
                                            ui.add_space((item.depth as f32) * 10.0);
                                            let is_active =
                                                item.page_index == Some(tab.current_page);
                                            let text = RichText::new(&item.title).size(12.2).color(
                                                if is_active {
                                                    pal.accent_soft
                                                } else {
                                                    ui.visuals().text_color()
                                                },
                                            );
                                            if ui
                                                .add(
                                                    egui::Button::new(text)
                                                        .frame(false)
                                                        .wrap_mode(egui::TextWrapMode::Truncate),
                                                )
                                                .clicked()
                                            {
                                                if let Some(p) = item.page_index {
                                                    target_page = Some(p);
                                                }
                                            }
                                        });
                                    }
                                });
                            if let Some(p) = target_page {
                                tab.jump_to_page(p);
                            }
                        }
                    }
                    SidebarTab::Bookmarks => {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_bookmark_label)
                                    .hint_text(format!("Bookmark page {}...", tab.current_page + 1))
                                    .desired_width(ui.available_width() - 48.0),
                            );
                            if ui.button("Add").clicked() {
                                let lbl = if self.new_bookmark_label.trim().is_empty() {
                                    format!("Page {}", tab.current_page + 1)
                                } else {
                                    self.new_bookmark_label.trim().to_string()
                                };
                                add_bm = Some((tab.path.clone(), tab.current_page, lbl));
                                self.new_bookmark_label.clear();
                            }
                        });
                        ui.add_space(6.0);
                        let bms = self.config.bookmarks_for(&tab.path);
                        if bms.is_empty() {
                            ui.label(
                                RichText::new("No saved bookmarks yet for this PDF.")
                                    .size(12.0)
                                    .color(ui.visuals().weak_text_color()),
                            );
                        } else {
                            ScrollArea::vertical()
                                .id_salt(("bms", tab.id))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for bm in bms {
                                        ui.horizontal(|ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(format!(
                                                            "p.{}  {}",
                                                            bm.page_index + 1,
                                                            bm.label
                                                        ))
                                                        .size(12.2),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                            {
                                                tab.jump_to_page(bm.page_index);
                                            }
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if ui.small_button("×").clicked() {
                                                        del_bm = Some((tab.path.clone(), bm.page_index));
                                                    }
                                                },
                                            );
                                        });
                                    }
                                });
                        }
                    }
                    SidebarTab::Search => {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut tab.search_query)
                                .hint_text("Search full document...")
                                .desired_width(ui.available_width()),
                        );
                        if resp.changed() {
                            tab.search_open = true;
                            run_sidebar_search = true;
                        }
                        ui.add_space(4.0);
                        if tab.searching {
                            ui.spinner();
                        } else if tab.search_hits.is_empty() {
                            ui.label(
                                RichText::new(if tab.search_query.is_empty() {
                                    "Type to search all pages"
                                } else {
                                    "No matches found"
                                })
                                .size(12.0)
                                .color(ui.visuals().weak_text_color()),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!("{} matches", tab.search_hits.len()))
                                    .size(11.5)
                                    .strong()
                                    .color(pal.accent_soft),
                            );
                            ui.add_space(4.0);
                            let mut clicked_hit: Option<(usize, usize)> = None;
                            ScrollArea::vertical()
                                .id_salt(("search_hits", tab.id))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for (idx, hit) in tab.search_hits.iter().enumerate() {
                                        let active = idx == tab.active_hit;
                                        let card = Frame::new()
                                            .fill(if active {
                                                pal.accent.gamma_multiply(0.26)
                                            } else {
                                                Color32::TRANSPARENT
                                            })
                                            .corner_radius(CornerRadius::same(6))
                                            .inner_margin(Margin::symmetric(6, 5));
                                        let r = card
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Page {}",
                                                        hit.page_index + 1
                                                    ))
                                                    .size(11.0)
                                                    .strong()
                                                    .color(pal.accent_soft),
                                                );
                                                ui.label(
                                                    RichText::new(&hit.snippet).size(11.8),
                                                );
                                            })
                                            .response
                                            .interact(Sense::click());
                                        if r.clicked() {
                                            clicked_hit = Some((idx, hit.page_index));
                                        }
                                    }
                                });
                            if let Some((idx, page)) = clicked_hit {
                                tab.active_hit = idx;
                                tab.search_open = true;
                                tab.jump_to_page(page);
                            }
                        }
                    }
                }
            });

        if let Some((path, page, label)) = add_bm {
            self.config.add_bookmark(&path, page, label);
            self.show_toast(format!("Bookmarked page {}", page + 1));
        }
        if let Some((path, page)) = del_bm {
            self.config.remove_bookmark(&path, page);
        }
        if let Some(cmd) = batch_cmd {
            let _ = self.engine.tx.send(cmd);
        }
        if let Some(m) = toast_msg {
            self.show_toast(m);
        }
        if run_sidebar_search {
            self.trigger_search();
        }
    }

    fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        let pal = self.config.theme.palette();
        let bg = pal.status_bar;
        let mut pomo_done = false;
        let mut apply_redactions_cmd: Option<WorkerCmd> = None;

        egui::Panel::bottom("status_bar")
            .exact_size(30.0)
            .frame(
                Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0, pal.border.gamma_multiply(0.65)))
                    .inner_margin(Margin::symmetric(12, 4)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let (tool_name, tool_desc) = match &self.active_tool {
                            ActiveTool::Select => ("Select", "A: Annotate  ·  Hold Z: Loupe  ·  Ctrl+K: Palette"),
                            ActiveTool::Hand => ("Hand Pan", "Drag to pan  ·  Esc to exit"),
                            ActiveTool::EditText => ("Edit Text", "Click any outlined text block to edit"),
                            ActiveTool::Highlight => ("Highlight", "Drag over text to highlight"),
                            ActiveTool::Underline => ("Underline", "Drag over text to underline"),
                            ActiveTool::Strikeout => ("Strikeout", "Drag over text to strike out"),
                            ActiveTool::Ink => ("Pro Pen", "Draw freehand  ·  Customize in Annotate dock"),
                            ActiveTool::StudyTape => ("Study Tape", "Drag over answers  ·  Click tape to peek"),
                            ActiveTool::VoiceNote => ("Voice Note", "Click page to record & pin audio"),
                            ActiveTool::TextBox => ("Text Box", "Click page to place text"),
                            ActiveTool::StickyNote => ("Sticky Note", "Click page to pin note"),
                            ActiveTool::Shape(ShapeKind::Rectangle) => ("Rectangle", "Drag to draw box"),
                            ActiveTool::Shape(ShapeKind::Line) => ("Line", "Drag to draw line"),
                            ActiveTool::Shape(ShapeKind::Arrow) => ("Arrow", "Drag to draw arrow"),
                            ActiveTool::PlaceStamp(_) => ("Stamp", "Click page to place  ·  Esc to cancel"),
                            ActiveTool::PlaceQr { .. } => ("QR Stamp", "Click page to place  ·  Esc to cancel"),
                            ActiveTool::PlaceImage { .. } => ("Image", "Click page to place  ·  Esc to cancel"),
                            ActiveTool::TableExtract => ("Table → CSV", "Drag around table to copy for Excel"),
                            ActiveTool::Measure => ("Measure", "Drag between two points"),
                            ActiveTool::Redact => ("Redact", "Drag over sensitive info, then Apply"),
                            ActiveTool::Snapshot => ("Snapshot", "Drag area to copy 250-DPI PNG"),
                        };

                        let is_special_tool = !matches!(self.active_tool, ActiveTool::Select);
                        let chip_resp = Frame::new()
                            .fill(if is_special_tool {
                                pal.accent.gamma_multiply(0.18)
                            } else {
                                pal.card_row_bg.gamma_multiply(0.75)
                            })
                            .stroke(Stroke::new(
                                1.0,
                                if is_special_tool {
                                    pal.accent.gamma_multiply(0.55)
                                } else {
                                    pal.border.gamma_multiply(0.6)
                                },
                            ))
                            .corner_radius(CornerRadius::same(99))
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let (dot_r, _) =
                                        ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                                    ui.painter().circle_filled(
                                        dot_r.center(),
                                        3.0,
                                        if is_special_tool {
                                            pal.accent
                                        } else {
                                            Color32::from_rgb(16, 185, 129)
                                        },
                                    );
                                    ui.label(
                                        RichText::new(tool_name)
                                            .size(10.6)
                                            .strong()
                                            .color(if is_special_tool {
                                                pal.accent_soft
                                            } else {
                                                ui.visuals().text_color()
                                            }),
                                    );
                                });
                            })
                            .response
                            .interact(Sense::click());
                        if is_special_tool {
                            if chip_resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if chip_resp
                                .on_hover_text("Click or press Esc to return to Select tool")
                                .clicked()
                            {
                                self.active_tool = ActiveTool::Select;
                            }
                        }
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(tool_desc)
                                .size(10.8)
                                .color(ui.visuals().weak_text_color()),
                        );

                        let redact_count = tab
                            .annotations
                            .iter()
                            .filter(|a| matches!(a, AnnotationItem::Redaction { .. }))
                            .count();
                        if redact_count > 0 {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("Apply Redactions ({redact_count})"))
                                            .size(10.6)
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(220, 38, 38))
                                    .corner_radius(CornerRadius::same(6)),
                                )
                                .clicked()
                            {
                                let reds: Vec<(usize, [f32; 4])> = tab
                                    .annotations
                                    .iter()
                                    .filter_map(|a| match a {
                                        AnnotationItem::Redaction { page_index, rect } => {
                                            Some((*page_index, *rect))
                                        }
                                        _ => None,
                                    })
                                    .collect();
                                tab.annotations
                                    .retain(|a| !matches!(a, AnnotationItem::Redaction { .. }));
                                apply_redactions_cmd = Some(WorkerCmd::ApplyRedactions {
                                    doc_id: tab.id,
                                    redactions: reds,
                                });
                            }
                        }

                        if matches!(self.active_tool, ActiveTool::Measure) {
                            ui.separator();
                            for u in [
                                MeasureUnit::Inches,
                                MeasureUnit::Mm,
                                MeasureUnit::Cm,
                                MeasureUnit::Feet,
                            ] {
                                if ui.selectable_label(self.measure_unit == u, u.label()).clicked()
                                {
                                    self.measure_unit = u;
                                }
                            }
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let pomo_label = if self.pomodoro_running {
                                if let Some(end) = self.pomodoro_end {
                                    let now = Instant::now();
                                    if now >= end {
                                        pomo_done = true;
                                        "Focus 00:00".to_string()
                                    } else {
                                        ui.ctx().request_repaint_after(Duration::from_secs(1));
                                        let rem = (end - now).as_secs();
                                        format!("Focus {:02}:{:02}", rem / 60, rem % 60)
                                    }
                                } else {
                                    "Focus 25:00".to_string()
                                }
                            } else {
                                "Focus 25:00".to_string()
                            };
                            let stats_tip = format!(
                                "Click to start/stop 25-min Pomodoro timer\nToday: {} min studied  ·  {} pages viewed",
                                self.config.study_minutes_today,
                                self.config.pages_read_today
                            );
                            if icons::animated_icon_pill(
                                ui,
                                "sb_pomo",
                                Icon::Clock,
                                &pomo_label,
                                self.pomodoro_running,
                                pal.accent,
                            )
                            .on_hover_text(stats_tip)
                            .clicked()
                            {
                                if self.pomodoro_running {
                                    self.pomodoro_running = false;
                                    self.pomodoro_end = None;
                                } else {
                                    self.pomodoro_running = true;
                                    self.pomodoro_end =
                                        Some(Instant::now() + Duration::from_secs(25 * 60));
                                }
                            }

                            let stat_chip = |ui: &mut egui::Ui, text: String| {
                                Frame::new()
                                    .fill(pal.card_row_bg.gamma_multiply(0.65))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(7, 2))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(text)
                                                .size(10.5)
                                                .color(ui.visuals().weak_text_color()),
                                        );
                                    });
                            };

                            if !tab.pages.is_empty() {
                                let rem_pages =
                                    tab.pages.len().saturating_sub(tab.current_page + 1);
                                let est_min = ((rem_pages as f32) * 1.4).ceil() as usize;
                                stat_chip(
                                    ui,
                                    if rem_pages == 0 {
                                        "Last page".to_string()
                                    } else {
                                        format!("~{est_min} min left")
                                    },
                                );
                            }
                            if let Some(sz) = tab.pages.get(tab.current_page) {
                                stat_chip(
                                    ui,
                                    format!("{:.1} × {:.1} in", sz.width / 72.0, sz.height / 72.0),
                                );
                            }
                            stat_chip(ui, format_bytes(tab.file_size));
                        });
                    } else {
                        ui.label(
                            RichText::new(format!(
                                "Rust PDF v{} Studio  •  PDF, PPTX, ODP, DOCX, MD, Translator & Student Study Suite  •  Ctrl+K Palette",
                                updater::CURRENT_VERSION
                            ))
                            .size(11.2)
                            .color(ui.visuals().weak_text_color()),
                        );
                    }
                });
            });

        if let Some(cmd) = apply_redactions_cmd {
            let _ = self.engine.tx.send(cmd);
        }
        if pomo_done {
            self.pomodoro_running = false;
            self.pomodoro_end = None;
            self.show_toast("Pomodoro 25-minute study session complete! Take a 5-min break.");
        }
    }

    fn render_welcome(&mut self, ui: &mut egui::Ui) {
        let mut open_clicked = false;
        let mut open_recent: Option<PathBuf> = None;
        let mut switch_theme: Option<ThemeMode> = None;
        let pal = self.config.theme.palette();

        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.06).max(20.0));

            Frame::new()
                .fill(pal.card_bg)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(CornerRadius::same(18))
                .shadow(egui::Shadow {
                    offset: [0, 12],
                    blur: 32,
                    spread: 0,
                    color: Color32::from_black_alpha(if pal.is_dark { 90 } else { 24 }),
                })
                .inner_margin(Margin::symmetric(36, 30))
                .show(ui, |ui| {
                    ui.set_max_width(620.0);
                    ui.vertical_centered(|ui| {
                        // Crisp painted vector emblem badge
                        let (emblem_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
                        ui.painter().circle_filled(
                            emblem_rect.center(),
                            26.0,
                            pal.accent.gamma_multiply(0.16),
                        );
                        ui.painter().circle_stroke(
                            emblem_rect.center(),
                            25.5,
                            Stroke::new(1.2, pal.accent.gamma_multiply(0.55)),
                        );
                        icons::paint_icon(
                            ui.painter(),
                            emblem_rect.shrink(13.0),
                            Icon::Document,
                            pal.accent_soft,
                        );
                        ui.add_space(10.0);

                        ui.horizontal(|ui| {
                            let title_w = 152.0;
                            let ver_w = 54.0;
                            let pad = ((ui.available_width() - title_w - ver_w) * 0.5).max(0.0);
                            ui.add_space(pad);
                            ui.label(
                                RichText::new("Rust PDF")
                                    .size(32.0)
                                    .strong()
                                    .color(ui.visuals().text_color()),
                            );
                            ui.add_space(6.0);
                            Frame::new()
                                .fill(pal.accent.gamma_multiply(0.18))
                                .stroke(Stroke::new(1.0, pal.accent.gamma_multiply(0.55)))
                                .corner_radius(CornerRadius::same(99))
                                .inner_margin(Margin::symmetric(9, 3))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("v{}", updater::CURRENT_VERSION))
                                            .size(11.0)
                                            .strong()
                                            .color(pal.accent_soft),
                                    );
                                });
                        });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Fast native Windows PDF, Presentation & Student Study Studio",
                            )
                            .size(12.8)
                            .color(ui.visuals().weak_text_color()),
                        );
                        ui.add_space(22.0);

                        // Elevated 4-tile animated vector-icon action grid
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            if icons::welcome_action_tile(
                                ui,
                                "w_open",
                                Icon::FolderOpen,
                                "Open File",
                                "PDF, PPTX, DOCX  •  Ctrl+O",
                                true,
                                pal.accent,
                                pal.card_row_bg,
                                pal.border,
                            )
                            .clicked()
                            {
                                open_clicked = true;
                            }
                            if icons::welcome_action_tile(
                                ui,
                                "w_notebook",
                                Icon::FilePlus,
                                "New Notebook",
                                "Blank / Lined  •  Ctrl+N",
                                false,
                                pal.accent,
                                pal.card_row_bg,
                                pal.border,
                            )
                            .clicked()
                            {
                                self.notebook_dialog.open = true;
                            }
                            if icons::welcome_action_tile(
                                ui,
                                "w_folder",
                                Icon::FolderSearch,
                                "Search Folder",
                                "Multi-PDF Course Search",
                                false,
                                pal.accent,
                                pal.card_row_bg,
                                pal.border,
                            )
                            .on_hover_text("Search across all lecture PDFs in a course folder")
                            .clicked()
                            {
                                self.folder_search_dialog.open = true;
                            }
                            if icons::welcome_action_tile(
                                ui,
                                "w_batch",
                                Icon::Layers,
                                "Batch Studio",
                                "Multi-File Queue Tools",
                                false,
                                pal.accent,
                                pal.card_row_bg,
                                pal.border,
                            )
                            .clicked()
                            {
                                self.batch_dialog.open = true;
                            }
                        });

                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(
                                "Drop any PDF, PPTX, ODP, DOCX, Markdown or TXT here  •  Press Ctrl+K for Command Palette",
                            )
                            .size(11.2)
                            .color(ui.visuals().weak_text_color()),
                        );
                    });

                    if !self.config.recent_files.is_empty() {
                        ui.add_space(18.0);
                        ui.separator();
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("Continue Reading")
                                .size(11.8)
                                .strong()
                                .color(ui.visuals().weak_text_color()),
                        );
                        ui.add_space(6.0);

                        for (idx, rf) in self.config.recent_files.iter().take(5).enumerate() {
                            let name = rf
                                .path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("Document.pdf");
                            let parent = rf
                                .path
                                .parent()
                                .map(|p| p.display().to_string())
                                .unwrap_or_default();

                            let row_id = ui.scope_id().with(("recent_row", idx));
                            let prev_hov = ui
                                .ctx()
                                .data(|d| d.get_temp::<bool>(row_id).unwrap_or(false));
                            let hov_t = ui
                                .ctx()
                                .animate_bool_with_time(row_id.with("anim"), prev_hov, 0.16);
                            let row_fill = icons::lerp_color(
                                pal.card_row_bg,
                                pal.accent.gamma_multiply(0.14),
                                hov_t,
                            );
                            let row_stroke = Stroke::new(
                                1.0,
                                icons::lerp_color(
                                    Color32::TRANSPARENT,
                                    pal.accent.gamma_multiply(0.65),
                                    hov_t,
                                ),
                            );

                            let row_resp = Frame::new()
                                .corner_radius(CornerRadius::same(9))
                                .stroke(row_stroke)
                                .inner_margin(Margin::symmetric(12, 8))
                                .fill(row_fill)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let (ic_r, _) = ui.allocate_exact_size(
                                            Vec2::splat(26.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            ic_r,
                                            CornerRadius::same(6),
                                            pal.accent.gamma_multiply(0.16),
                                        );
                                        icons::paint_icon(
                                            ui.painter(),
                                            ic_r.shrink(5.5),
                                            Icon::Document,
                                            pal.accent_soft,
                                        );
                                        ui.add_space(4.0);
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(name).size(12.5).strong());
                                            ui.label(
                                                RichText::new(truncate_middle(&parent, 48))
                                                    .size(10.6)
                                                    .color(ui.visuals().weak_text_color()),
                                            );
                                        });
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if rf.page_count > 0 {
                                                let frac = ((rf.last_page + 1) as f32
                                                    / rf.page_count as f32)
                                                    .clamp(0.0, 1.0);
                                                let pct = (frac * 100.0).round() as u32;
                                                ui.vertical(|ui| {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "p.{}/{} ({pct}%)",
                                                            rf.last_page + 1,
                                                            rf.page_count
                                                        ))
                                                        .size(11.0)
                                                        .color(pal.accent_soft),
                                                    );
                                                    let (bar_r, _) = ui.allocate_exact_size(
                                                        Vec2::new(66.0, 3.5),
                                                        Sense::hover(),
                                                    );
                                                    ui.painter().rect_filled(
                                                        bar_r,
                                                        CornerRadius::same(2),
                                                        pal.border.gamma_multiply(0.6),
                                                    );
                                                    let fill_r = Rect::from_min_size(
                                                        bar_r.min,
                                                        Vec2::new(bar_r.width() * frac, bar_r.height()),
                                                    );
                                                    ui.painter().rect_filled(
                                                        fill_r,
                                                        CornerRadius::same(2),
                                                        pal.accent,
                                                    );
                                                });
                                            }
                                        });
                                    });
                                })
                                .response
                                .interact(Sense::click());

                            ui.ctx()
                                .data_mut(|d| d.insert_temp(row_id, row_resp.hovered()));
                            if row_resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if row_resp.clicked() {
                                open_recent = Some(rf.path.clone());
                            }
                            ui.add_space(5.0);
                        }
                    }

                    // Interactive animated theme swatch bar
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Theme — {}", self.config.theme.label()))
                                .size(11.2)
                                .color(ui.visuals().weak_text_color()),
                        );
                        ui.add_space(6.0);
                        for &mode in ThemeMode::ALL {
                            let mp = mode.palette();
                            let active = self.config.theme == mode;
                            let (r, resp) =
                                ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            let ht = ui.ctx().animate_bool_with_time(
                                ui.scope_id().with(("theme_dot", mode.label())),
                                resp.hovered() || active,
                                0.16,
                            );
                            ui.painter()
                                .circle_filled(r.center(), 5.5 + ht * 1.2, mp.accent);
                            if ht > 0.05 {
                                ui.painter().circle_stroke(
                                    r.center(),
                                    7.8,
                                    Stroke::new(
                                        1.6,
                                        if active {
                                            ui.visuals().strong_text_color()
                                        } else {
                                            mp.accent.gamma_multiply(0.7 * ht)
                                        },
                                    ),
                                );
                            }
                            if resp.on_hover_text(mode.label()).clicked() {
                                switch_theme = Some(mode);
                            }
                        }
                    });
                });
        });

        if let Some(mode) = switch_theme {
            self.config.theme = mode;
            apply_theme(ui.ctx(), mode);
            self.config.save();
        }
        if open_clicked {
            self.open_file_dialog();
        }
        if let Some(p) = open_recent {
            if p.exists() {
                self.open_path(p);
            } else {
                self.show_toast("File no longer exists at that path");
            }
        }
    }

    fn render_page_organizer(&mut self, ui: &mut egui::Ui) {
        let paper_theme = self.config.paper_theme;
        let mut cmd_to_send: Option<WorkerCmd> = None;
        let mut open_page: Option<usize> = None;

        let tab = &mut self.tabs[self.active_tab];
        let page_count = tab.pages.len();
        let doc_id = tab.id;

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(
                RichText::new(format!("Page Organizer — {} ({} pages)", tab.title, page_count))
                    .size(15.0)
                    .strong(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                if ui.button("Close Organizer").clicked() {
                    tab.organizer_mode = false;
                }
            });
        });
        ui.separator();

        let card_w = 190.0;
        let cols = ((ui.available_width() - 24.0) / (card_w + 14.0)).floor().max(1.0) as usize;

        ScrollArea::vertical()
            .id_salt(("organizer_grid", doc_id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(8.0);
                let mut p = 0usize;
                while p < page_count {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        for _ in 0..cols {
                            if p >= page_count {
                                break;
                            }
                            let cur_p = p;
                            let is_cur = cur_p == tab.current_page;

                            if !tab.thumb_cache.contains_key(&cur_p)
                                && !tab.in_flight_thumbs.contains(&cur_p)
                            {
                                tab.in_flight_thumbs.insert(cur_p);
                                let _ = self.engine.tx.send(WorkerCmd::RenderPage {
                                    doc_id,
                                    page_index: cur_p,
                                    width_px: THUMB_WIDTH_PX,
                                    rotation_steps: tab.rotation_steps,
                                    paper_theme,
                                    is_thumbnail: true,
                                });
                            }

                            Frame::new()
                                .fill(ui.visuals().faint_bg_color)
                                .stroke(if is_cur {
                                    Stroke::new(2.0, ui.visuals().selection.bg_fill)
                                } else {
                                    Stroke::new(1.0, Color32::from_gray(70))
                                })
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::same(8))
                                .show(ui, |ui| {
                                    ui.set_width(card_w - 16.0);
                                    ui.vertical_centered(|ui| {
                                        let (img_rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(146.0, 190.0),
                                            Sense::click(),
                                        );
                                        ui.painter().rect_filled(
                                            img_rect,
                                            CornerRadius::same(4),
                                            paper_placeholder_color(paper_theme),
                                        );
                                        if let Some(cached) = tab.thumb_cache.get_mut(&cur_p) {
                                            tab.lru_clock += 1;
                                            cached.last_used = tab.lru_clock;
                                            ui.painter().image(
                                                cached.handle.id(),
                                                img_rect,
                                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                                Color32::WHITE,
                                            );
                                        }
                                        if resp.double_clicked() {
                                            open_page = Some(cur_p);
                                        }
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(format!("Page {}", cur_p + 1)).strong(),
                                        );
                                        ui.horizontal(|ui| {
                                            if ui
                                                .add_enabled(cur_p > 0, egui::Button::new("<").small())
                                                .on_hover_text("Move left")
                                                .clicked()
                                            {
                                                cmd_to_send = Some(WorkerCmd::MovePage {
                                                    doc_id,
                                                    from_index: cur_p,
                                                    to_index: cur_p - 1,
                                                });
                                            }
                                            if ui
                                                .add_enabled(
                                                    cur_p + 1 < page_count,
                                                    egui::Button::new(">").small(),
                                                )
                                                .on_hover_text("Move right")
                                                .clicked()
                                            {
                                                cmd_to_send = Some(WorkerCmd::MovePage {
                                                    doc_id,
                                                    from_index: cur_p,
                                                    to_index: cur_p + 1,
                                                });
                                            }
                                            if ui
                                                .small_button("Rot")
                                                .on_hover_text("Rotate 90° CW")
                                                .clicked()
                                            {
                                                cmd_to_send =
                                                    Some(WorkerCmd::RotatePagePermanent {
                                                        doc_id,
                                                        page_index: cur_p,
                                                        clockwise: true,
                                                    });
                                            }
                                            if ui
                                                .add_enabled(
                                                    page_count > 1,
                                                    egui::Button::new("Del").small(),
                                                )
                                                .on_hover_text("Delete page")
                                                .clicked()
                                            {
                                                tab.annotations
                                                    .retain_mut(|a| a.remap_after_delete(cur_p));
                                                cmd_to_send = Some(WorkerCmd::DeletePage {
                                                    doc_id,
                                                    page_index: cur_p,
                                                });
                                            }
                                        });
                                    });
                                });
                            ui.add_space(8.0);
                            p += 1;
                        }
                    });
                    ui.add_space(10.0);
                }
            });

        if let Some(p) = open_page {
            tab.organizer_mode = false;
            tab.jump_to_page(p);
        }
        if let Some(cmd) = cmd_to_send {
            let _ = self.engine.tx.send(cmd);
        }
    }

    fn render_document_viewport(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.tabs[self.active_tab].organizer_mode {
            self.render_page_organizer(ui);
            return;
        }

        // Thin reading progress bar along the top edge of the viewport
        {
            let tab = &self.tabs[self.active_tab];
            if !tab.pages.is_empty() {
                let frac = (tab.current_page + 1) as f32 / tab.pages.len() as f32;
                let (bar_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 3.0),
                    Sense::hover(),
                );
                let pal = self.config.theme.palette();
                ui.painter().rect_filled(
                    bar_rect,
                    CornerRadius::ZERO,
                    pal.border.gamma_multiply(0.5),
                );
                let fill_rect = Rect::from_min_size(
                    bar_rect.min,
                    Vec2::new(bar_rect.width() * frac.clamp(0.0, 1.0), bar_rect.height()),
                );
                ui.painter()
                    .rect_filled(fill_rect, CornerRadius::ZERO, pal.accent);
            }
        }

        if self.reflow_mode {
            self.render_reflow_reader(ui);
            return;
        }

        self.ensure_image_textures(ctx);

        let avail = ui.available_size();
        let split_enabled = self.tabs[self.active_tab].split_enabled;
        let main_avail = if split_enabled {
            Vec2::new((avail.x * 0.5 - 6.0).max(200.0), avail.y)
        } else {
            avail
        };
        self.last_viewport_size = main_avail;

        // Ctrl + Mouse Wheel smooth zoom
        let ctrl_scroll = ui.input(|i| {
            if i.modifiers.command && i.smooth_scroll_delta.y.abs() > 0.1 {
                Some(i.smooth_scroll_delta.y)
            } else {
                None
            }
        });
        if let Some(dy) = ctrl_scroll {
            self.adjust_zoom(if dy > 0.0 { 1.1 } else { 1.0 / 1.1 });
        }

        if split_enabled {
            ui.horizontal(|ui| {
                ui.allocate_ui(main_avail, |ui| {
                    self.render_primary_canvas(ui, ctx, main_avail);
                });
                ui.separator();
                let right_avail = ui.available_size();
                ui.allocate_ui(right_avail, |ui| {
                    self.render_split_compare_pane(ui, ctx, right_avail);
                });
            });
        } else {
            self.render_primary_canvas(ui, ctx, main_avail);
        }
    }

    fn render_split_compare_pane(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, avail: Vec2) {
        let paper_theme = self.config.paper_theme;
        let ppp = ctx.pixels_per_point();
        let tab = &mut self.tabs[self.active_tab];
        if tab.pages.is_empty() {
            return;
        }
        let page_count = tab.pages.len();
        tab.split_page = tab.split_page.min(page_count - 1);

        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new("Compare Pane").size(12.0).strong());
            if ui
                .add_enabled(tab.split_page > 0, egui::Button::new("<").small())
                .clicked()
            {
                tab.split_page -= 1;
            }
            ui.label(format!("Page {} / {}", tab.split_page + 1, page_count));
            if ui
                .add_enabled(tab.split_page + 1 < page_count, egui::Button::new(">").small())
                .clicked()
            {
                tab.split_page += 1;
            }
            if ui.small_button("Sync").clicked() {
                tab.split_page = tab.current_page;
            }
        });
        ui.separator();

        let p = tab.split_page;
        let pane_avail = ui.available_size();
        let pt = tab.rotated_size_pt(p);
        let zoom = ((pane_avail.x - 32.0).max(120.0) / (pt.x * (96.0 / 72.0)).max(1.0))
            .min((pane_avail.y - 24.0).max(120.0) / (pt.y * (96.0 / 72.0)).max(1.0))
            .clamp(0.2, 4.0);
        let sz = tab.page_display_size(p, zoom);

        ScrollArea::both()
            .id_salt(("split_pane", tab.id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (canvas_rect, _) = ui.allocate_exact_size(
                    Vec2::new(avail.x.max(sz.x + 24.0), avail.y.max(sz.y + 24.0)),
                    Sense::hover(),
                );
                let rect = Rect::from_center_size(canvas_rect.center(), sz);
                let desired_px = ((rect.width() * ppp).round() as u32).clamp(128, 3840);
                let bucket_px = ((desired_px + 31) / 32) * 32;

                let needs_render = match tab.page_cache.get(&p) {
                    Some(c) => {
                        c.rotation_steps != tab.rotation_steps
                            || c.paper_theme != paper_theme
                            || (c.rendered_width_px as i32 - bucket_px as i32).abs() > 64
                    }
                    None => true,
                };
                if needs_render
                    && tab.in_flight_pages.get(&p)
                        != Some(&(bucket_px, tab.rotation_steps, paper_theme))
                {
                    tab.in_flight_pages
                        .insert(p, (bucket_px, tab.rotation_steps, paper_theme));
                    let _ = self.engine.tx.send(WorkerCmd::RenderPage {
                        doc_id: tab.id,
                        page_index: p,
                        width_px: bucket_px,
                        rotation_steps: tab.rotation_steps,
                        paper_theme,
                        is_thumbnail: false,
                    });
                }

                ui.painter()
                    .rect_filled(rect, CornerRadius::same(2), paper_placeholder_color(paper_theme));
                if let Some(cached) = tab.page_cache.get_mut(&p) {
                    tab.lru_clock += 1;
                    cached.last_used = tab.lru_clock;
                    ui.painter().image(
                        cached.handle.id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
            });
    }

    fn render_primary_canvas(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, avail: Vec2) {
        let paper_theme = self.config.paper_theme;
        let view_mode = self.config.view_mode;
        let ppp = ctx.pixels_per_point();
        let active_tool = self.active_tool.clone();
        let annot_color = self.annot_color;
        let annot_stroke_width = self.annot_stroke_width;
        let pen_kind = self.pen_kind;
        let tape_style = self.tape_style;
        let pen_opacity = self.pen_opacity;
        let playing_vn = self.audio.playing_voice_note();
        let auto_scroll = self.auto_scroll;
        let auto_scroll_speed = self.auto_scroll_speed;
        let measure_unit = self.measure_unit;
        let measure_scale = self.measure_scale;
        let focus_ruler = self.focus_ruler;
        let loupe_active = !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_down(Key::Z));
        let mut active_measure = self.active_measure;
        let mut middle_anchor = self.middle_autoscroll_anchor;
        let mut middle_press_start = self.middle_press_start;
        let mut middle_dragging = self.middle_dragging;

        let tab = &mut self.tabs[self.active_tab];

        if tab.loading {
            ui.centered_and_justified(|ui| {
                ui.vertical_centered(|ui| {
                    ui.spinner();
                    ui.add_space(8.0);
                    ui.label("Opening PDF...");
                });
            });
            return;
        }
        if let Some(err) = &tab.error {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new(err)
                        .color(ui.visuals().hyperlink_color)
                        .size(14.0),
                );
            });
            return;
        }
        if tab.pages.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label("This PDF document has no pages.");
            });
            return;
        }

        let zoom = tab.effective_zoom(avail, view_mode);
        let page_count = tab.pages.len();
        let mut copy_text_page: Option<usize> = None;
        let mut toast_msg: Option<String> = None;
        let mut snapshot_req: Option<(usize, [f32; 4])> = None;
        let mut open_url: Option<String> = None;
        let mut jump_target: Option<usize> = None;
        let mut stamp_placed = false;
        let mut translate_req: Option<String> = None;
        let mut define_req: Option<String> = None;
        let mut read_sel_req: Option<String> = None;
        let mut toggle_vn_req: Option<PathBuf> = None;
        let mut new_voice_pin: Option<(usize, [f32; 2])> = None;
        let mut make_card_req: Option<(usize, String)> = None;
        let mut send_notes_req: Option<(usize, String)> = None;
        let legend = self.config.color_legend.clone();

        // Precompute content dimensions for all view modes (supports smooth middle-click autoscroll & pan)
        let mut page_y_offsets: Vec<f32> = Vec::with_capacity(page_count);
        let mut total_height = PAGE_GAP_PT;
        let mut max_width = avail.x;

        if view_mode == ViewMode::Continuous {
            for p in 0..page_count {
                page_y_offsets.push(total_height);
                let sz = tab.page_display_size(p, zoom);
                total_height += sz.y + PAGE_GAP_PT;
                max_width = max_width.max(sz.x + 48.0);
            }
        } else {
            let p = tab.current_page.min(page_count - 1);
            let sz = tab.page_display_size(p, zoom);
            let spread_mult = match view_mode {
                ViewMode::BookSpread | ViewMode::BookSpreadCover => 2.05,
                _ => 1.0,
            };
            max_width = avail.x.max(sz.x * spread_mult + 48.0);
            total_height = avail.y.max(sz.y + 36.0);
        }

        let max_scroll_x = (max_width - avail.x).max(0.0);
        let max_scroll_y = (total_height - avail.y).max(0.0);
        let viewport_rect = ui.available_rect_before_wrap();
        let mut apply_scroll_x = false;
        let mut apply_scroll_y = false;

        // Native Windows Middle-Mouse Autoscroll (tap middle button to toggle) & Middle-Drag Pan!
        let (mid_pressed, mid_down, mid_released, other_pressed, primary_down, ptr_pos, ptr_delta, dt) =
            ctx.input(|i| {
                (
                    i.pointer.button_pressed(egui::PointerButton::Middle),
                    i.pointer.button_down(egui::PointerButton::Middle),
                    i.pointer.button_released(egui::PointerButton::Middle),
                    i.pointer.primary_pressed() || i.pointer.secondary_pressed(),
                    i.pointer.primary_down(),
                    i.pointer.hover_pos().or_else(|| i.pointer.interact_pos()),
                    i.pointer.delta(),
                    i.stable_dt.min(0.1),
                )
            });

        if let Some(anchor) = middle_anchor {
            if mid_pressed || other_pressed {
                middle_anchor = None;
                middle_press_start = None;
                middle_dragging = false;
            } else if let Some(cur) = ptr_pos {
                let d = cur - anchor;
                let vx = autoscroll_velocity(d.x);
                let vy = autoscroll_velocity(d.y);
                if vx.abs() > 0.01 {
                    tab.scroll_offset_x = (tab.scroll_offset_x + vx * dt).clamp(0.0, max_scroll_x);
                    apply_scroll_x = true;
                }
                if vy.abs() > 0.01 {
                    tab.scroll_offset_y = (tab.scroll_offset_y + vy * dt).clamp(0.0, max_scroll_y);
                    apply_scroll_y = true;
                }
                if vx.abs() > vy.abs() && vx.abs() > 0.01 {
                    ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
                } else if vy.abs() > 0.01 {
                    ctx.set_cursor_icon(CursorIcon::ResizeVertical);
                } else {
                    ctx.set_cursor_icon(CursorIcon::AllScroll);
                }
                ctx.request_repaint();
            }
        } else {
            if mid_pressed {
                if let Some(pos) = ptr_pos {
                    if viewport_rect.contains(pos) {
                        middle_press_start = Some(pos);
                        middle_dragging = false;
                    }
                }
            }
            if mid_down {
                if let (Some(start), Some(cur)) = (middle_press_start, ptr_pos) {
                    if middle_dragging || cur.distance(start) > 6.0 {
                        middle_dragging = true;
                        if ptr_delta.x.abs() > 0.0 {
                            tab.scroll_offset_x =
                                (tab.scroll_offset_x - ptr_delta.x).clamp(0.0, max_scroll_x);
                            apply_scroll_x = true;
                        }
                        if ptr_delta.y.abs() > 0.0 {
                            tab.scroll_offset_y =
                                (tab.scroll_offset_y - ptr_delta.y).clamp(0.0, max_scroll_y);
                            apply_scroll_y = true;
                        }
                        ctx.set_cursor_icon(CursorIcon::Grabbing);
                    }
                }
            }
            if mid_released {
                if let Some(start) = middle_press_start.take() {
                    if !middle_dragging && viewport_rect.contains(start) {
                        middle_anchor = Some(start);
                        ctx.request_repaint();
                    }
                }
                middle_dragging = false;
            }
        }

        // Smooth Hand-tool pan when ActiveTool::Hand is active
        if matches!(active_tool, ActiveTool::Hand) && primary_down && middle_anchor.is_none() {
            if let Some(pos) = ptr_pos {
                if viewport_rect.contains(pos) && ptr_delta.length_sq() > 0.0 {
                    tab.scroll_offset_x =
                        (tab.scroll_offset_x - ptr_delta.x).clamp(0.0, max_scroll_x);
                    tab.scroll_offset_y =
                        (tab.scroll_offset_y - ptr_delta.y).clamp(0.0, max_scroll_y);
                    apply_scroll_x = true;
                    apply_scroll_y = true;
                    ctx.set_cursor_icon(CursorIcon::Grabbing);
                }
            }
        }

        let mut scroll_area = ScrollArea::both()
            .id_salt(("pdf_viewport", tab.id, view_mode as u8))
            .auto_shrink([false, false]);

        if view_mode == ViewMode::Continuous {
            if let Some(target_p) = tab.pending_scroll_to_page.take() {
                if let Some(&y) = page_y_offsets.get(target_p) {
                    tab.scroll_offset_y = (y - 12.0).max(0.0);
                    apply_scroll_y = true;
                }
            } else if auto_scroll && middle_anchor.is_none() {
                tab.scroll_offset_y = (tab.scroll_offset_y + auto_scroll_speed * dt).min(max_scroll_y);
                apply_scroll_y = true;
                ctx.request_repaint();
            }
        } else {
            tab.pending_scroll_to_page = None;
        }

        if apply_scroll_x {
            scroll_area = scroll_area.horizontal_scroll_offset(tab.scroll_offset_x);
        }
        if apply_scroll_y {
            scroll_area = scroll_area.vertical_scroll_offset(tab.scroll_offset_y);
        }

        let scroll_out = scroll_area.show_viewport(ui, |ui, viewport| {
            if !apply_scroll_x {
                tab.scroll_offset_x = viewport.min.x;
            }
            if !apply_scroll_y {
                tab.scroll_offset_y = viewport.min.y;
            }

            let pages_to_draw: Vec<(usize, Rect)> = match view_mode {
                ViewMode::SinglePage => {
                    let p = tab.current_page.min(page_count - 1);
                    let sz = tab.page_display_size(p, zoom);
                    let cw = avail.x.max(sz.x + 48.0);
                    let ch = avail.y.max(sz.y + 36.0);
                    let (canvas_rect, _) =
                        ui.allocate_exact_size(Vec2::new(cw, ch), Sense::hover());
                    vec![(p, Rect::from_center_size(canvas_rect.center(), sz))]
                }
                ViewMode::BookSpread | ViewMode::BookSpreadCover => {
                    let p = tab.current_page.min(page_count - 1);
                    let pair: Vec<usize> = if view_mode == ViewMode::BookSpreadCover && p == 0 {
                        vec![0]
                    } else {
                        let left = if view_mode == ViewMode::BookSpreadCover {
                            if p % 2 == 0 { p - 1 } else { p }
                        } else {
                            p - (p % 2)
                        };
                        if left + 1 < page_count {
                            vec![left, left + 1]
                        } else {
                            vec![left]
                        }
                    };
                    let sizes: Vec<Vec2> = pair
                        .iter()
                        .map(|&idx| tab.page_display_size(idx, zoom))
                        .collect();
                    let spread_w: f32 =
                        sizes.iter().map(|s| s.x).sum::<f32>() + if sizes.len() == 2 { 10.0 } else { 0.0 };
                    let spread_h = sizes.iter().map(|s| s.y).fold(0.0f32, f32::max);
                    let cw = avail.x.max(spread_w + 48.0);
                    let ch = avail.y.max(spread_h + 36.0);
                    let (canvas_rect, _) =
                        ui.allocate_exact_size(Vec2::new(cw, ch), Sense::hover());
                    let start_x = canvas_rect.center().x - spread_w * 0.5;
                    let top_y = canvas_rect.center().y - spread_h * 0.5;
                    let mut out = Vec::new();
                    let mut cx = start_x;
                    for (idx, sz) in pair.into_iter().zip(sizes.into_iter()) {
                        out.push((idx, Rect::from_min_size(Pos2::new(cx, top_y), sz)));
                        cx += sz.x + 10.0;
                    }
                    out
                }
                ViewMode::Continuous => {
                    let (canvas_rect, _) =
                        ui.allocate_exact_size(Vec2::new(max_width, total_height), Sense::hover());

                    let mut visible = Vec::new();
                    let mut best_page = tab.current_page;
                    let mut best_overlap = 0.0f32;
                    let view_min_y = viewport.min.y;
                    let view_max_y = viewport.max.y;

                    for p in 0..page_count {
                        let y = page_y_offsets[p];
                        let sz = tab.page_display_size(p, zoom);
                        if y + sz.y < view_min_y - 320.0 {
                            continue;
                        }
                        if y > view_max_y + 320.0 {
                            break;
                        }
                        let page_top = canvas_rect.min.y + y;
                        let page_left = canvas_rect.min.x + ((max_width - sz.x) * 0.5).max(16.0);
                        let rect = Rect::from_min_size(Pos2::new(page_left, page_top), sz);
                        visible.push((p, rect));

                        let overlap = (y + sz.y).min(view_max_y) - y.max(view_min_y);
                        if overlap > best_overlap {
                            best_overlap = overlap;
                            best_page = p;
                        }
                    }

                    if best_overlap > 0.0 && best_page != tab.current_page {
                        tab.current_page = best_page;
                        tab.page_input = (best_page + 1).to_string();
                    }
                    visible
                }
            };

            for (p, rect) in pages_to_draw {
                // Lazy-request interactive text/link data for visible pages
                if !tab.requested_page_data.contains(&p) {
                    tab.requested_page_data.insert(p);
                    let _ = self.engine.tx.send(WorkerCmd::ExtractPageData {
                        doc_id: tab.id,
                        page_index: p,
                    });
                }

                // Request crisp page render if missing or stale
                let desired_px = ((rect.width() * ppp).round() as u32).clamp(128, 3840);
                let bucket_px = ((desired_px + 31) / 32) * 32;
                let needs_render = match tab.page_cache.get(&p) {
                    Some(c) => {
                        c.rotation_steps != tab.rotation_steps
                            || c.paper_theme != paper_theme
                            || (c.rendered_width_px as i32 - bucket_px as i32).abs() > 64
                    }
                    None => true,
                };
                if needs_render
                    && tab.in_flight_pages.get(&p)
                        != Some(&(bucket_px, tab.rotation_steps, paper_theme))
                {
                    tab.in_flight_pages
                        .insert(p, (bucket_px, tab.rotation_steps, paper_theme));
                    let _ = self.engine.tx.send(WorkerCmd::RenderPage {
                        doc_id: tab.id,
                        page_index: p,
                        width_px: bucket_px,
                        rotation_steps: tab.rotation_steps,
                        paper_theme,
                        is_thumbnail: false,
                    });
                }

                // 1. Page shadow + paper + rendered PDF bitmap
                let painter = ui.painter();
                painter.rect_filled(
                    rect.translate(Vec2::new(0.0, 3.0)).expand(2.0),
                    CornerRadius::same(4),
                    Color32::from_black_alpha(48),
                );
                painter.rect_filled(
                    rect,
                    CornerRadius::same(2),
                    paper_placeholder_color(paper_theme),
                );

                if let Some(cached) = tab.page_cache.get_mut(&p) {
                    tab.lru_clock += 1;
                    cached.last_used = tab.lru_clock;
                    painter.image(
                        cached.handle.id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    painter.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        format!("Rendering page {}...", p + 1),
                        FontId::proportional(13.0),
                        ui.visuals().weak_text_color(),
                    );
                }

                // 2. Draw user annotations overlay + selection handles for this page
                draw_page_annotations(
                    painter,
                    &tab.annotations,
                    p,
                    tab.rotation_steps,
                    rect,
                    tab.selected_annot,
                    ui.visuals().selection.bg_fill,
                    &self.image_textures,
                    playing_vn.as_deref(),
                );

                // 3. Draw search highlights
                let pal = crate::theme::current_palette(ctx);
                if tab.search_open && !tab.search_hits.is_empty() {
                    for (hit_idx, hit) in tab.search_hits.iter().enumerate() {
                        if hit.page_index != p {
                            continue;
                        }
                        let is_active = hit_idx == tab.active_hit;
                        let fill = if is_active {
                            Color32::from_rgba_unmultiplied(
                                pal.accent.r(),
                                pal.accent.g(),
                                pal.accent.b(),
                                120,
                            )
                        } else {
                            Color32::from_rgba_unmultiplied(255, 224, 66, 90)
                        };
                        for &r in &hit.rects {
                            let hrect = map_normalized_rect(r, tab.rotation_steps, rect);
                            painter.rect_filled(hrect, CornerRadius::same(2), fill);
                        }
                    }
                }

                // 4. Draw text selection highlights (synced to active theme accent!)
                if let Some((sel_p, _, sel_rects)) = tab.selected_text_and_rects() {
                    if sel_p == p {
                        let sel_fill = Color32::from_rgba_unmultiplied(
                            pal.accent.r(),
                            pal.accent.g(),
                            pal.accent.b(),
                            84,
                        );
                        for r in sel_rects {
                            let hrect = map_normalized_rect(r, tab.rotation_steps, rect);
                            painter.rect_filled(hrect, CornerRadius::same(2), sel_fill);
                        }
                    }
                }

                // 4b. Draw editable text-block outlines when EditText tool is active
                if matches!(active_tool, ActiveTool::EditText) {
                    if let Some(pdata) = tab.page_data.get(&p) {
                        let hover_norm = page_resp_hover_pos_pre(ui, rect, tab.rotation_steps);
                        for tb in &pdata.text_blocks {
                            let tr = map_normalized_rect(tb.rect, tab.rotation_steps, rect)
                                .expand(2.0);
                            let is_hovered = hover_norm
                                .map(|n| {
                                    n[0] >= tb.rect[0] - 0.005
                                        && n[0] <= tb.rect[2] + 0.005
                                        && n[1] >= tb.rect[1] - 0.005
                                        && n[1] <= tb.rect[3] + 0.005
                                })
                                .unwrap_or(false);
                            let stroke = if is_hovered {
                                Stroke::new(1.8, pal.accent)
                            } else {
                                Stroke::new(1.0, pal.accent_soft.gamma_multiply(0.55))
                            };
                            if is_hovered {
                                painter.rect_filled(
                                    tr,
                                    CornerRadius::same(2),
                                    Color32::from_rgba_unmultiplied(
                                        pal.accent.r(),
                                        pal.accent.g(),
                                        pal.accent.b(),
                                        34,
                                    ),
                                );
                            }
                            painter.rect_stroke(
                                tr,
                                CornerRadius::same(2),
                                stroke,
                                egui::StrokeKind::Outside,
                            );
                        }
                    }
                }

                // 5. Interactive input handling per page
                let sense = if matches!(active_tool, ActiveTool::Hand) {
                    Sense::click()
                } else {
                    Sense::click_and_drag()
                };
                let page_resp = ui.interact(
                    rect,
                    ui.scope_id().with(("page_inter", tab.id, p)),
                    sense,
                );

                // Show appropriate cursor & link hover tooltips
                if let Some(hover_pos) = page_resp.hover_pos() {
                    let norm = screen_to_unrotated_norm(hover_pos, rect, tab.rotation_steps);
                    // Sticky note & Voice note hover tooltips
                    for ann in &tab.annotations {
                        match ann {
                            AnnotationItem::StickyNote {
                                page_index,
                                pos,
                                text,
                                ..
                            } if *page_index == p => {
                                let npos = map_normalized_point(*pos, tab.rotation_steps, rect);
                                if hover_pos.distance(npos) < 16.0 {
                                    egui::Tooltip::always_open(
                                        ctx.clone(),
                                        ui.layer_id(),
                                        egui::Id::unique(("note_tip", p)),
                                        hover_pos + Vec2::new(14.0, 14.0),
                                    )
                                    .show(|ui| {
                                        ui.label(RichText::new("Sticky Note").strong());
                                        ui.label(text);
                                    });
                                }
                            }
                            AnnotationItem::VoiceNote {
                                page_index,
                                pos,
                                label,
                                duration_secs,
                                audio_path,
                                ..
                            } if *page_index == p => {
                                let npos = map_normalized_point(*pos, tab.rotation_steps, rect);
                                if hover_pos.distance(npos) < 22.0 {
                                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                                    let is_playing =
                                        playing_vn.as_deref() == Some(audio_path.as_path());
                                    egui::Tooltip::always_open(
                                        ctx.clone(),
                                        ui.layer_id(),
                                        egui::Id::unique(("vn_tip", p)),
                                        hover_pos + Vec2::new(14.0, 14.0),
                                    )
                                    .show(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "Voice Note ({:.0}s) — {}",
                                                duration_secs,
                                                if is_playing {
                                                    "Click to Stop"
                                                } else {
                                                    "Click to Play"
                                                }
                                            ))
                                            .strong()
                                            .color(pal.accent_soft),
                                        );
                                        if !label.trim().is_empty() {
                                            ui.label(label);
                                        }
                                    });
                                }
                            }
                            _ => {}
                        }
                    }

                    match &active_tool {
                        ActiveTool::Select => {
                            if let Some(pdata) = tab.page_data.get(&p) {
                                if let Some(link) = find_link_at(pdata, norm) {
                                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                                    let tip = match &link.target {
                                        LinkTarget::Url(u) => format!("Open link: {u}"),
                                        LinkTarget::Page(pg) => format!("Jump to page {}", pg + 1),
                                    };
                                    if page_resp.clicked() {
                                        match &link.target {
                                            LinkTarget::Url(u) => open_url = Some(u.clone()),
                                            LinkTarget::Page(pg) => jump_target = Some(*pg),
                                        }
                                    } else {
                                        if let LinkTarget::Page(pg) = link.target {
                                            if !tab.thumb_cache.contains_key(&pg)
                                                && !tab.in_flight_thumbs.contains(&pg)
                                            {
                                                tab.in_flight_thumbs.insert(pg);
                                                let _ = self.engine.tx.send(WorkerCmd::RenderPage {
                                                    doc_id: tab.id,
                                                    page_index: pg,
                                                    width_px: THUMB_WIDTH_PX,
                                                    rotation_steps: tab.rotation_steps,
                                                    paper_theme,
                                                    is_thumbnail: true,
                                                });
                                            }
                                            let thumb_id =
                                                tab.thumb_cache.get(&pg).map(|c| c.handle.id());
                                            egui::Tooltip::always_open(
                                                ctx.clone(),
                                                ui.layer_id(),
                                                egui::Id::unique(("link_preview", p, pg)),
                                                hover_pos + Vec2::new(16.0, 16.0),
                                            )
                                            .show(|ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Preview: Page {} (click to jump)",
                                                        pg + 1
                                                    ))
                                                    .size(11.5)
                                                    .strong(),
                                                );
                                                if let Some(tid) = thumb_id {
                                                    let sz = tab.rotated_size_pt(pg);
                                                    let aspect =
                                                        (sz.y / sz.x.max(1.0)).clamp(0.5, 2.0);
                                                    ui.image((
                                                        tid,
                                                        Vec2::new(148.0, 148.0 * aspect),
                                                    ));
                                                } else {
                                                    ui.spinner();
                                                }
                                            });
                                        } else {
                                            egui::Tooltip::always_open(
                                                ctx.clone(),
                                                ui.layer_id(),
                                                egui::Id::unique(("link_tip", p)),
                                                hover_pos + Vec2::new(12.0, 16.0),
                                            )
                                            .show(|ui| {
                                                ui.label(tip);
                                            });
                                        }
                                    }
                                } else if find_nearest_char(pdata, norm, 0.025).is_some() {
                                    ctx.set_cursor_icon(CursorIcon::Text);
                                    // Smart Inline Citation Hover ([12])!
                                    if !tab.references.is_empty() {
                                        if let Some(cit_num) =
                                            student::detect_citation_at(&pdata.chars, norm)
                                        {
                                            if let Some(ref_text) = tab.references.get(&cit_num) {
                                                egui::Tooltip::always_open(
                                                    ctx.clone(),
                                                    ui.layer_id(),
                                                    egui::Id::unique(("cit_tip", p, cit_num)),
                                                    hover_pos + Vec2::new(14.0, 14.0),
                                                )
                                                .show(|ui| {
                                                    ui.set_max_width(360.0);
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "Reference [{cit_num}]"
                                                        ))
                                                        .size(11.5)
                                                        .strong()
                                                        .color(pal.accent_soft),
                                                    );
                                                    ui.label(RichText::new(ref_text).size(12.0));
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        ActiveTool::Highlight | ActiveTool::Underline | ActiveTool::Strikeout => {
                            ctx.set_cursor_icon(CursorIcon::Text);
                        }
                        ActiveTool::Ink
                        | ActiveTool::Shape(_)
                        | ActiveTool::Redact
                        | ActiveTool::Snapshot
                        | ActiveTool::TableExtract
                        | ActiveTool::Measure
                        | ActiveTool::StudyTape
                        | ActiveTool::VoiceNote
                        | ActiveTool::TextBox
                        | ActiveTool::StickyNote => {
                            ctx.set_cursor_icon(CursorIcon::Crosshair);
                        }
                        ActiveTool::PlaceQr { data, side, modules } => {
                            ctx.set_cursor_icon(CursorIcon::Crosshair);
                            let qr_r = [
                                (norm[0] - 0.08).clamp(0.01, 0.83),
                                (norm[1] - 0.062).clamp(0.01, 0.86),
                                (norm[0] + 0.08).clamp(0.17, 0.99),
                                (norm[1] + 0.062).clamp(0.14, 0.99),
                            ];
                            let preview = AnnotationItem::QrStamp {
                                page_index: p,
                                rect: qr_r,
                                data: data.clone(),
                                side: *side,
                                modules: modules.clone(),
                            };
                            draw_page_annotations(
                                painter,
                                std::slice::from_ref(&preview),
                                p,
                                tab.rotation_steps,
                                rect,
                                None,
                                ui.visuals().selection.bg_fill,
                                &self.image_textures,
                                None,
                            );
                        }
                        ActiveTool::PlaceImage { width, height, .. } => {
                            ctx.set_cursor_icon(CursorIcon::Crosshair);
                            let aspect = (*height as f32 / (*width).max(1) as f32).clamp(0.15, 3.0);
                            let bw = 0.30f32;
                            let bh = (bw * aspect * 0.77).clamp(0.05, 0.50);
                            let r = [
                                (norm[0] - bw * 0.5).clamp(0.01, 0.99 - bw),
                                (norm[1] - bh * 0.5).clamp(0.01, 0.99 - bh),
                                (norm[0] + bw * 0.5).clamp(bw, 0.99),
                                (norm[1] + bh * 0.5).clamp(bh, 0.99),
                            ];
                            let sr = map_normalized_rect(r, tab.rotation_steps, rect);
                            painter.rect_filled(
                                sr,
                                CornerRadius::same(2),
                                Color32::from_rgba_unmultiplied(59, 130, 246, 45),
                            );
                            painter.rect_stroke(
                                sr,
                                CornerRadius::same(2),
                                Stroke::new(1.5, ui.visuals().selection.bg_fill),
                                egui::StrokeKind::Outside,
                            );
                        }
                        ActiveTool::PlaceStamp(stamp_kind) => {
                            ctx.set_cursor_icon(CursorIcon::Crosshair);
                            let preview_rect = default_stamp_rect(norm, stamp_kind);
                            let preview_item = AnnotationItem::Stamp {
                                page_index: p,
                                rect: preview_rect,
                                kind: stamp_kind.clone(),
                            };
                            draw_page_annotations(
                                painter,
                                std::slice::from_ref(&preview_item),
                                p,
                                tab.rotation_steps,
                                rect,
                                None,
                                ui.visuals().selection.bg_fill,
                                &self.image_textures,
                                None,
                            );
                        }
                        ActiveTool::Hand => {
                            ctx.set_cursor_icon(CursorIcon::Grab);
                        }
                        ActiveTool::EditText => {
                            ctx.set_cursor_icon(CursorIcon::Text);
                        }
                    }
                }

                // Tool interaction handlers
                match &active_tool {
                    ActiveTool::Select
                    | ActiveTool::Highlight
                    | ActiveTool::Underline
                    | ActiveTool::Strikeout => {
                        let is_select = matches!(active_tool, ActiveTool::Select);
                        if page_resp.drag_started() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                // In Select mode, check if user grabbed an existing annotation or its resize corner first!
                                let mut grabbed_annot = false;
                                if is_select {
                                    if let Some(sel_idx) = tab.selected_annot {
                                        if let Some(ann) = tab.annotations.get(sel_idx) {
                                            if ann.page_index() == p && ann.is_resizable() {
                                                if let Some(br) = ann.bounding_rect() {
                                                    let handle_pos = map_normalized_point(
                                                        [br[2], br[3]],
                                                        tab.rotation_steps,
                                                        rect,
                                                    );
                                                    if pos.distance(handle_pos) <= 13.0 {
                                                        tab.annot_drag =
                                                            Some(AnnotDragMode::Resize {
                                                                idx: sel_idx,
                                                            });
                                                        grabbed_annot = true;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if !grabbed_annot {
                                        if let Some(hit_idx) =
                                            hit_test_annotation(&tab.annotations, p, norm)
                                        {
                                            tab.selected_annot = Some(hit_idx);
                                            tab.selection = None;
                                            tab.annot_drag = Some(AnnotDragMode::Move {
                                                idx: hit_idx,
                                                last_norm: norm,
                                            });
                                            grabbed_annot = true;
                                        }
                                    }
                                }

                                if !grabbed_annot {
                                    tab.selected_annot = None;
                                    if let Some(pdata) = tab.page_data.get(&p) {
                                        if let Some(idx) = find_nearest_char(pdata, norm, 0.04) {
                                            tab.selection = Some(TextSelection {
                                                page_index: p,
                                                anchor_char: idx,
                                                focus_char: idx,
                                            });
                                        } else {
                                            tab.selection = None;
                                        }
                                    }
                                }
                            }
                        }
                        if page_resp.clicked() && is_select {
                            // Clicking anywhere on a page clears active text selection immediately!
                            tab.selection = None;
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                let hit = hit_test_annotation(&tab.annotations, p, norm);
                                // Clicking a StudyTape strip peeks/hides; clicking a VoiceNote plays/stops!
                                if let Some(hidx) = hit {
                                    match tab.annotations.get_mut(hidx) {
                                        Some(AnnotationItem::StudyTape { revealed, .. }) => {
                                            *revealed = !*revealed;
                                        }
                                        Some(AnnotationItem::VoiceNote { audio_path, .. }) => {
                                            toggle_vn_req = Some(audio_path.clone());
                                        }
                                        _ => {}
                                    }
                                }
                                tab.selected_annot = hit;
                            }
                        }
                        if page_resp.dragged() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                if let Some(drag) = tab.annot_drag {
                                    match drag {
                                        AnnotDragMode::Move { idx, last_norm } => {
                                            let dx = norm[0] - last_norm[0];
                                            let dy = norm[1] - last_norm[1];
                                            if let Some(ann) = tab.annotations.get_mut(idx) {
                                                ann.translate(dx, dy);
                                            }
                                            tab.annot_drag = Some(AnnotDragMode::Move {
                                                idx,
                                                last_norm: norm,
                                            });
                                        }
                                        AnnotDragMode::Resize { idx } => {
                                            if let Some(ann) = tab.annotations.get_mut(idx) {
                                                ann.resize_bottom_right(norm);
                                            }
                                        }
                                    }
                                } else if let (Some(pdata), Some(sel)) =
                                    (tab.page_data.get(&p), tab.selection.as_mut())
                                {
                                    if sel.page_index == p {
                                        if let Some(idx) = find_nearest_char(pdata, norm, 0.08) {
                                            sel.focus_char = idx;
                                        }
                                    }
                                }
                            }
                        }
                        if page_resp.drag_stopped() {
                            tab.annot_drag = None;
                            // If a markup tool is active, immediately create Highlight/Underline/Strikeout
                            if !matches!(active_tool, ActiveTool::Select) {
                                if let Some((sp, sel_text, rects)) = tab.selected_text_and_rects() {
                                    let item = match active_tool {
                                        ActiveTool::Highlight => AnnotationItem::Highlight {
                                            page_index: sp,
                                            rects,
                                            color: annot_color,
                                            quote: sel_text,
                                        },
                                        ActiveTool::Underline => AnnotationItem::Underline {
                                            page_index: sp,
                                            rects,
                                            color: annot_color,
                                            quote: sel_text,
                                        },
                                        ActiveTool::Strikeout => AnnotationItem::Strikeout {
                                            page_index: sp,
                                            rects,
                                            color: annot_color,
                                            quote: sel_text,
                                        },
                                        _ => unreachable!(),
                                    };
                                    tab.annotations.push(item);
                                    tab.redo_stack.clear();
                                    tab.selection = None;
                                }
                            }
                        }
                    }
                    ActiveTool::Ink => {
                        if page_resp.drag_started() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                tab.active_ink = Some((p, vec![norm]));
                            }
                        } else if page_resp.dragged() {
                            if let (Some(pos), Some((ip, pts))) =
                                (page_resp.interact_pointer_pos(), tab.active_ink.as_mut())
                            {
                                if *ip == p {
                                    let norm =
                                        screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                    pts.push(norm);
                                }
                            }
                        } else if page_resp.drag_stopped() {
                            if let Some((ip, pts)) = tab.active_ink.take() {
                                if pts.len() >= 2 {
                                    let alpha =
                                        (pen_opacity * 255.0).round().clamp(25.0, 255.0) as u8;
                                    tab.annotations.push(AnnotationItem::Ink {
                                        page_index: ip,
                                        strokes: vec![pts],
                                        color: [annot_color[0], annot_color[1], annot_color[2], alpha],
                                        width_pt: annot_stroke_width,
                                        pen_kind,
                                    });
                                    tab.redo_stack.clear();
                                }
                            }
                        }
                        // Live ink stroke preview matching exact PenKind, Width & Opacity!
                        if let Some((ip, pts)) = &tab.active_ink {
                            if *ip == p && pts.len() >= 2 {
                                let sp: Vec<Pos2> = pts
                                    .iter()
                                    .map(|&pt| map_normalized_point(pt, tab.rotation_steps, rect))
                                    .collect();
                                let alpha =
                                    (pen_opacity * 255.0).round().clamp(25.0, 255.0) as u8;
                                draw_ink_stroke(
                                    painter,
                                    &sp,
                                    [annot_color[0], annot_color[1], annot_color[2], alpha],
                                    annot_stroke_width,
                                    pen_kind,
                                );
                            }
                        }
                    }
                    ActiveTool::VoiceNote => {
                        if page_resp.clicked() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                new_voice_pin = Some((p, norm));
                            }
                        }
                    }
                    ActiveTool::Shape(kind) => {
                        if page_resp.drag_started() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                tab.active_drag_rect = Some((p, norm, norm));
                            }
                        } else if page_resp.dragged() {
                            if let (Some(pos), Some((dp, _, end))) =
                                (page_resp.interact_pointer_pos(), tab.active_drag_rect.as_mut())
                            {
                                if *dp == p {
                                    *end = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                }
                            }
                        } else if page_resp.drag_stopped() {
                            if let Some((dp, start, end)) = tab.active_drag_rect.take() {
                                if (end[0] - start[0]).hypot(end[1] - start[1]) > 0.008 {
                                    tab.annotations.push(AnnotationItem::Shape {
                                        page_index: dp,
                                        kind: *kind,
                                        start,
                                        end,
                                        color: [annot_color[0], annot_color[1], annot_color[2], 255],
                                        width_pt: annot_stroke_width,
                                    });
                                }
                            }
                        }
                        if let Some((dp, start, end)) = tab.active_drag_rect {
                            if dp == p {
                                let preview = AnnotationItem::Shape {
                                    page_index: p,
                                    kind: *kind,
                                    start,
                                    end,
                                    color: [annot_color[0], annot_color[1], annot_color[2], 255],
                                    width_pt: annot_stroke_width,
                                };
                                draw_page_annotations(
                                    painter,
                                    std::slice::from_ref(&preview),
                                    p,
                                    tab.rotation_steps,
                                    rect,
                                    None,
                                    ui.visuals().selection.bg_fill,
                                    &self.image_textures,
                                    None,
                                );
                            }
                        }
                    }
                    ActiveTool::Redact => {
                        if page_resp.drag_started() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                tab.active_drag_rect = Some((p, norm, norm));
                            }
                        } else if page_resp.dragged() {
                            if let (Some(pos), Some((dp, _, end))) =
                                (page_resp.interact_pointer_pos(), tab.active_drag_rect.as_mut())
                            {
                                if *dp == p {
                                    *end = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                }
                            }
                        } else if page_resp.drag_stopped() {
                            if let Some((dp, start, end)) = tab.active_drag_rect.take() {
                                let r = [
                                    start[0].min(end[0]),
                                    start[1].min(end[1]),
                                    start[0].max(end[0]),
                                    start[1].max(end[1]),
                                ];
                                if (r[2] - r[0]) > 0.008 && (r[3] - r[1]) > 0.008 {
                                    tab.annotations.push(AnnotationItem::Redaction {
                                        page_index: dp,
                                        rect: r,
                                    });
                                    tab.redo_stack.clear();
                                    toast_msg = Some(
                                        "Marked for redaction — click 'Apply Redactions' in Tools tab to burn permanently"
                                            .to_string(),
                                    );
                                }
                            }
                        }
                        if let Some((dp, start, end)) = tab.active_drag_rect {
                            if dp == p {
                                let r = [
                                    start[0].min(end[0]),
                                    start[1].min(end[1]),
                                    start[0].max(end[0]),
                                    start[1].max(end[1]),
                                ];
                                let sr = map_normalized_rect(r, tab.rotation_steps, rect);
                                painter.rect_filled(
                                    sr,
                                    CornerRadius::ZERO,
                                    Color32::from_rgba_unmultiplied(0, 0, 0, 170),
                                );
                                painter.rect_stroke(
                                    sr,
                                    CornerRadius::ZERO,
                                    Stroke::new(2.0, Color32::from_rgb(239, 68, 68)),
                                    egui::StrokeKind::Outside,
                                );
                            }
                        }
                    }
                    ActiveTool::Snapshot => {
                        if page_resp.drag_started() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, 0);
                                tab.active_drag_rect = Some((p, norm, norm));
                            }
                        } else if page_resp.dragged() {
                            if let (Some(pos), Some((dp, _, end))) =
                                (page_resp.interact_pointer_pos(), tab.active_drag_rect.as_mut())
                            {
                                if *dp == p {
                                    *end = screen_to_unrotated_norm(pos, rect, 0);
                                }
                            }
                        } else if page_resp.drag_stopped() {
                            if let Some((dp, start, end)) = tab.active_drag_rect.take() {
                                let r = [
                                    start[0].min(end[0]),
                                    start[1].min(end[1]),
                                    start[0].max(end[0]),
                                    start[1].max(end[1]),
                                ];
                                if (r[2] - r[0]) > 0.01 && (r[3] - r[1]) > 0.01 {
                                    snapshot_req = Some((dp, r));
                                }
                            }
                        }
                        if let Some((dp, start, end)) = tab.active_drag_rect {
                            if dp == p {
                                let srect = Rect::from_two_pos(
                                    Pos2::new(
                                        rect.min.x + start[0] * rect.width(),
                                        rect.min.y + start[1] * rect.height(),
                                    ),
                                    Pos2::new(
                                        rect.min.x + end[0] * rect.width(),
                                        rect.min.y + end[1] * rect.height(),
                                    ),
                                );
                                painter.rect_filled(
                                    srect,
                                    CornerRadius::ZERO,
                                    Color32::from_rgba_unmultiplied(
                                        pal.accent.r(),
                                        pal.accent.g(),
                                        pal.accent.b(),
                                        38,
                                    ),
                                );
                                painter.rect_stroke(
                                    srect,
                                    CornerRadius::ZERO,
                                    Stroke::new(1.8, pal.accent),
                                    egui::StrokeKind::Outside,
                                );
                            }
                        }
                    }
                    ActiveTool::TextBox | ActiveTool::StickyNote => {
                        if page_resp.clicked() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                tab.pending_text_box = Some(PendingTextPlacement {
                                    page_index: p,
                                    pos: norm,
                                    is_sticky_note: matches!(active_tool, ActiveTool::StickyNote),
                                    input: String::new(),
                                });
                            }
                        }
                    }
                    ActiveTool::PlaceStamp(kind) => {
                        if page_resp.clicked() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                let stamp_rect = default_stamp_rect(norm, kind);
                                tab.annotations.push(AnnotationItem::Stamp {
                                    page_index: p,
                                    rect: stamp_rect,
                                    kind: kind.clone(),
                                });
                                tab.redo_stack.clear();
                                stamp_placed = true;
                                toast_msg =
                                    Some("Placed stamp/signature (Ctrl+S to save)".to_string());
                            }
                        }
                    }
                    ActiveTool::PlaceQr { data, side, modules } => {
                        if page_resp.clicked() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                let qr_r = [
                                    (norm[0] - 0.08).clamp(0.01, 0.83),
                                    (norm[1] - 0.062).clamp(0.01, 0.86),
                                    (norm[0] + 0.08).clamp(0.17, 0.99),
                                    (norm[1] + 0.062).clamp(0.14, 0.99),
                                ];
                                tab.annotations.push(AnnotationItem::QrStamp {
                                    page_index: p,
                                    rect: qr_r,
                                    data: data.clone(),
                                    side: *side,
                                    modules: modules.clone(),
                                });
                                tab.redo_stack.clear();
                                tab.selected_annot = Some(tab.annotations.len() - 1);
                                stamp_placed = true;
                                toast_msg = Some("Placed QR code stamp (drag or resize anytime)".into());
                            }
                        }
                    }
                    ActiveTool::PlaceImage {
                        png_bytes,
                        width,
                        height,
                        rgba,
                    } => {
                        if page_resp.clicked() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                let aspect =
                                    (*height as f32 / (*width).max(1) as f32).clamp(0.15, 3.0);
                                let bw = 0.30f32;
                                let bh = (bw * aspect * 0.77).clamp(0.05, 0.50);
                                let x0 = (norm[0] - bw * 0.5).clamp(0.01, 0.99 - bw);
                                let y0 = (norm[1] - bh * 0.5).clamp(0.01, 0.99 - bh);
                                tab.annotations.push(AnnotationItem::ImageStamp {
                                    page_index: p,
                                    rect: [x0, y0, x0 + bw, y0 + bh],
                                    png_bytes: png_bytes.clone(),
                                    width: *width,
                                    height: *height,
                                    rgba: rgba.clone(),
                                });
                                tab.redo_stack.clear();
                                tab.selected_annot = Some(tab.annotations.len() - 1);
                                stamp_placed = true;
                                toast_msg =
                                    Some("Placed image onto PDF (drag corner to resize)".into());
                            }
                        }
                    }
                    ActiveTool::TableExtract => {
                        if page_resp.drag_started() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                tab.active_drag_rect = Some((p, norm, norm));
                            }
                        } else if page_resp.dragged() {
                            if let (Some(pos), Some((dp, _, end))) =
                                (page_resp.interact_pointer_pos(), tab.active_drag_rect.as_mut())
                            {
                                if *dp == p {
                                    *end = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                }
                            }
                        } else if page_resp.drag_stopped() {
                            if let Some((dp, start, end)) = tab.active_drag_rect.take() {
                                let r = [
                                    start[0].min(end[0]),
                                    start[1].min(end[1]),
                                    start[0].max(end[0]),
                                    start[1].max(end[1]),
                                ];
                                if let Some(pdata) = tab.page_data.get(&dp) {
                                    let tsv = v4_tools::extract_table_tsv(&pdata.chars, r);
                                    if tsv.is_empty() {
                                        toast_msg = Some("No table text found in that box".into());
                                    } else if let Ok(mut cb) = arboard::Clipboard::new() {
                                        let rows = tsv.lines().count();
                                        let _ = cb.set_text(tsv);
                                        toast_msg = Some(format!(
                                            "Extracted {rows} table row(s) as TSV — press Ctrl+V in Excel or Sheets!"
                                        ));
                                    }
                                }
                            }
                        }
                        if let Some((dp, start, end)) = tab.active_drag_rect {
                            if dp == p {
                                let r = [
                                    start[0].min(end[0]),
                                    start[1].min(end[1]),
                                    start[0].max(end[0]),
                                    start[1].max(end[1]),
                                ];
                                let sr = map_normalized_rect(r, tab.rotation_steps, rect);
                                painter.rect_filled(
                                    sr,
                                    CornerRadius::ZERO,
                                    Color32::from_rgba_unmultiplied(16, 185, 129, 36),
                                );
                                painter.rect_stroke(
                                    sr,
                                    CornerRadius::ZERO,
                                    Stroke::new(2.0, Color32::from_rgb(16, 185, 129)),
                                    egui::StrokeKind::Outside,
                                );
                            }
                        }
                    }
                    ActiveTool::Measure => {
                        if page_resp.drag_started() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                active_measure = Some((p, norm, norm));
                            }
                        } else if page_resp.dragged() {
                            if let (Some(pos), Some((mp, _, end))) =
                                (page_resp.interact_pointer_pos(), active_measure.as_mut())
                            {
                                if *mp == p {
                                    *end = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                }
                            }
                        }
                        if let Some((mp, start, end)) = active_measure {
                            if mp == p {
                                let p0 = map_normalized_point(start, tab.rotation_steps, rect);
                                let p1 = map_normalized_point(end, tab.rotation_steps, rect);
                                let col = Color32::from_rgb(56, 189, 248);
                                painter.line_segment([p0, p1], Stroke::new(2.2, col));
                                painter.circle_filled(p0, 4.0, col);
                                painter.circle_filled(p1, 4.0, col);

                                let psz = tab.pages.get(p).copied().unwrap_or(PageSizePt {
                                    width: 612.0,
                                    height: 792.0,
                                });
                                let dx_pt = (end[0] - start[0]) * psz.width;
                                let dy_pt = (end[1] - start[1]) * psz.height;
                                let dist_pt = dx_pt.hypot(dy_pt) * measure_scale;
                                let val = measure_unit.from_points(dist_pt);
                                let badge_txt = format!("{:.2} {}", val, measure_unit.label());
                                let mid = Pos2::new((p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5 - 16.0);
                                let br = Rect::from_center_size(mid, Vec2::new(82.0, 22.0));
                                painter.rect_filled(
                                    br,
                                    CornerRadius::same(5),
                                    Color32::from_rgba_unmultiplied(15, 23, 42, 235),
                                );
                                painter.rect_stroke(
                                    br,
                                    CornerRadius::same(5),
                                    Stroke::new(1.0, col),
                                    egui::StrokeKind::Inside,
                                );
                                painter.text(
                                    br.center(),
                                    egui::Align2::CENTER_CENTER,
                                    badge_txt,
                                    FontId::proportional(11.5),
                                    Color32::WHITE,
                                );
                            }
                        }
                    }
                    ActiveTool::StudyTape => {
                        if page_resp.clicked() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                if let Some(hidx) = hit_test_annotation(&tab.annotations, p, norm) {
                                    if let Some(AnnotationItem::StudyTape { revealed, .. }) =
                                        tab.annotations.get_mut(hidx)
                                    {
                                        *revealed = !*revealed;
                                    }
                                }
                            }
                        } else if page_resp.drag_started() {
                            if let Some(pos) = page_resp.interact_pointer_pos() {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                tab.active_drag_rect = Some((p, norm, norm));
                            }
                        } else if page_resp.dragged() {
                            if let (Some(pos), Some((dp, _, end))) =
                                (page_resp.interact_pointer_pos(), tab.active_drag_rect.as_mut())
                            {
                                if *dp == p {
                                    *end = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                }
                            }
                        } else if page_resp.drag_stopped() {
                            if let Some((dp, start, end)) = tab.active_drag_rect.take() {
                                let r = [
                                    start[0].min(end[0]),
                                    start[1].min(end[1]),
                                    start[0].max(end[0]),
                                    start[1].max(end[1]),
                                ];
                                if (r[2] - r[0]) > 0.008 && (r[3] - r[1]) > 0.008 {
                                    tab.annotations.push(AnnotationItem::StudyTape {
                                        page_index: dp,
                                        rect: r,
                                        color: [annot_color[0], annot_color[1], annot_color[2], 255],
                                        revealed: false,
                                        style: tape_style,
                                    });
                                    tab.redo_stack.clear();
                                    toast_msg = Some(
                                        "Placed Study Tape — click any tape strip to peek/hide!"
                                            .into(),
                                    );
                                }
                            }
                        }
                        if let Some((dp, start, end)) = tab.active_drag_rect {
                            if dp == p {
                                let r = [
                                    start[0].min(end[0]),
                                    start[1].min(end[1]),
                                    start[0].max(end[0]),
                                    start[1].max(end[1]),
                                ];
                                let sr = map_normalized_rect(r, tab.rotation_steps, rect);
                                draw_study_tape(
                                    painter,
                                    sr,
                                    [annot_color[0], annot_color[1], annot_color[2], 255],
                                    false,
                                    tape_style,
                                );
                            }
                        }
                    }
                    ActiveTool::Hand => {}
                    ActiveTool::EditText => {
                        if page_resp.clicked() {
                            if let (Some(pos), Some(pdata)) =
                                (page_resp.interact_pointer_pos(), tab.page_data.get(&p))
                            {
                                let norm = screen_to_unrotated_norm(pos, rect, tab.rotation_steps);
                                if let Some(tb) = pdata.text_blocks.iter().find(|tb| {
                                    norm[0] >= tb.rect[0] - 0.008
                                        && norm[0] <= tb.rect[2] + 0.008
                                        && norm[1] >= tb.rect[1] - 0.008
                                        && norm[1] <= tb.rect[3] + 0.008
                                }) {
                                    tab.pending_text_edit = Some(PendingTextEdit {
                                        page_index: p,
                                        obj_index: tb.obj_index,
                                        text: tb.text.clone(),
                                        font_size: tb.font_size,
                                        color: tb.color,
                                        bold: tb.is_bold,
                                    });
                                }
                            }
                        }
                    }
                }

                // Hold-to-Magnify Loupe (hold Z over any rendered page)
                if loupe_active {
                    if let Some(hpos) = page_resp.hover_pos() {
                        if let Some(cached) = tab.page_cache.get(&p) {
                            let uv_x = ((hpos.x - rect.min.x) / rect.width().max(1.0)).clamp(0.0, 1.0);
                            let uv_y = ((hpos.y - rect.min.y) / rect.height().max(1.0)).clamp(0.0, 1.0);
                            let zoom_f = 3.0f32;
                            let loupe_sz = 172.0f32;
                            let half_u = (loupe_sz / (2.0 * rect.width().max(1.0) * zoom_f)).clamp(0.02, 0.35);
                            let half_v = (loupe_sz / (2.0 * rect.height().max(1.0) * zoom_f)).clamp(0.02, 0.35);
                            let uv = Rect::from_min_max(
                                Pos2::new((uv_x - half_u).clamp(0.0, 1.0 - half_u * 2.0), (uv_y - half_v).clamp(0.0, 1.0 - half_v * 2.0)),
                                Pos2::new((uv_x + half_u).clamp(half_u * 2.0, 1.0), (uv_y + half_v).clamp(half_v * 2.0, 1.0)),
                            );
                            let loupe_center = Pos2::new(hpos.x, (hpos.y - 104.0).max(rect.min.y + 92.0));
                            let lr = Rect::from_center_size(loupe_center, Vec2::splat(loupe_sz));
                            let fg = ctx.layer_painter(egui::LayerId::new(
                                egui::Order::Foreground,
                                egui::Id::unique("loupe_layer"),
                            ));
                            fg.rect_filled(lr.expand(3.0), CornerRadius::same(12), Color32::from_rgb(20, 22, 28));
                            fg.image(cached.handle.id(), lr, uv, Color32::WHITE);
                            fg.rect_stroke(
                                lr.expand(1.0),
                                CornerRadius::same(10),
                                Stroke::new(2.2, pal.accent),
                                egui::StrokeKind::Outside,
                            );
                            fg.line_segment(
                                [Pos2::new(lr.center().x - 8.0, lr.center().y), Pos2::new(lr.center().x + 8.0, lr.center().y)],
                                Stroke::new(1.0, pal.accent.gamma_multiply(0.65)),
                            );
                            fg.line_segment(
                                [Pos2::new(lr.center().x, lr.center().y - 8.0), Pos2::new(lr.center().x, lr.center().y + 8.0)],
                                Stroke::new(1.0, pal.accent.gamma_multiply(0.65)),
                            );
                        }
                    }
                }

                // Right-click context menu per page
                page_resp.context_menu(|ui| {
                    if let Some((_, sel_text, sel_rects)) = tab.selected_text_and_rects() {
                        if ui.button("Copy Selected Text (Ctrl+C)").clicked() {
                            if let Ok(mut cb) = arboard::Clipboard::new() {
                                let _ = cb.set_text(sel_text.clone());
                                toast_msg = Some("Copied selected text".to_string());
                            }
                            ui.close();
                        }
                        if ui.button("Translate Selected Text").clicked() {
                            translate_req = Some(sel_text.clone());
                            ui.close();
                        }
                        if ui.button("Highlight Selected Text").clicked() {
                            tab.annotations.push(AnnotationItem::Highlight {
                                page_index: p,
                                rects: sel_rects,
                                color: [250, 204, 21, 140],
                                quote: sel_text,
                            });
                            tab.selection = None;
                            ui.close();
                        }
                        ui.separator();
                    }
                    if ui.button(format!("Copy All Text on Page {}", p + 1)).clicked() {
                        copy_text_page = Some(p);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Rotate View 90° CW").clicked() {
                        tab.rotation_steps = (tab.rotation_steps + 1) % 4;
                        tab.invalidate_renders();
                        ui.close();
                    }
                    if ui.button("Fit Width").clicked() {
                        tab.zoom_mode = ZoomMode::FitWidth;
                        tab.invalidate_renders();
                        ui.close();
                    }
                    if ui.button("Fit Page").clicked() {
                        tab.zoom_mode = ZoomMode::FitPage;
                        tab.invalidate_renders();
                        ui.close();
                    }
                });
            }
        });

        // Animated, theme-synced floating quick-action bar when text is selected!
        let pal_bar = crate::theme::current_palette(ctx);
        let has_sel_bar =
            matches!(active_tool, ActiveTool::Select) && tab.selected_text_and_rects().is_some();
        let bar_anim = ctx.animate_bool_with_time(
            egui::Id::unique("sel_quick_bar_anim"),
            has_sel_bar,
            0.18,
        );
        let mut quick_bar_rect: Option<Rect> = None;
        if matches!(active_tool, ActiveTool::Select) {
            if let Some((sel_p, sel_text, sel_rects)) = tab.selected_text_and_rects() {
                let mut clear_sel = false;
                let slide_y = 70.0 + 14.0 * bar_anim;
                let area_resp = egui::Area::new(egui::Id::unique("sel_quick_bar"))
                    .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, slide_y))
                    .show(ctx, |ui| {
                        Frame::new()
                            .fill(pal_bar.card_bg.gamma_multiply(0.98))
                            .stroke(Stroke::new(1.2, pal_bar.accent.gamma_multiply(0.75)))
                            .corner_radius(CornerRadius::same(11))
                            .shadow(egui::Shadow {
                                offset: [0, 8],
                                blur: 22,
                                spread: 0,
                                color: Color32::from_black_alpha(if pal_bar.is_dark { 130 } else { 42 }),
                            })
                            .inner_margin(Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    if icons::quick_bar_btn(
                                        ui,
                                        "qb_translate",
                                        Icon::Translate,
                                        "Translate",
                                        true,
                                        pal_bar.accent,
                                    )
                                    .clicked()
                                    {
                                        translate_req = Some(sel_text.clone());
                                        clear_sel = true;
                                    }
                                    if icons::quick_bar_btn(
                                        ui,
                                        "qb_read",
                                        Icon::Volume,
                                        "Read",
                                        false,
                                        pal_bar.accent,
                                    )
                                    .on_hover_text("Read selected text aloud using your Default Voice")
                                    .clicked()
                                    {
                                        read_sel_req = Some(sel_text.clone());
                                        clear_sel = true;
                                    }
                                    if icons::quick_bar_btn(
                                        ui,
                                        "qb_define",
                                        Icon::Sparkle,
                                        "Define",
                                        false,
                                        pal_bar.accent,
                                    )
                                    .on_hover_text("Look up word or concept in Dictionary / Wikipedia")
                                    .clicked()
                                    {
                                        define_req = Some(sel_text.clone());
                                        clear_sel = true;
                                    }
                                    if icons::quick_bar_btn(
                                        ui,
                                        "qb_card",
                                        Icon::Card,
                                        "Card",
                                        false,
                                        pal_bar.accent,
                                    )
                                    .on_hover_text("Create an Anki/Quiz flashcard from this selection")
                                    .clicked()
                                    {
                                        make_card_req = Some((sel_p, sel_text.clone()));
                                        clear_sel = true;
                                    }
                                    if icons::quick_bar_btn(
                                        ui,
                                        "qb_notes",
                                        Icon::Notes,
                                        "Notes",
                                        false,
                                        pal_bar.accent,
                                    )
                                    .on_hover_text("Append quote with clickable [p. N] link to Cornell Scratchpad")
                                    .clicked()
                                    {
                                        send_notes_req = Some((sel_p, sel_text.clone()));
                                        clear_sel = true;
                                    }
                                    if icons::quick_bar_btn(
                                        ui,
                                        "qb_copy",
                                        Icon::Copy,
                                        "Copy",
                                        false,
                                        pal_bar.accent,
                                    )
                                    .clicked()
                                    {
                                        if let Ok(mut cb) = arboard::Clipboard::new() {
                                            let _ = cb.set_text(sel_text.clone());
                                            toast_msg =
                                                Some("Copied selected text to clipboard".to_string());
                                        }
                                        clear_sel = true;
                                    }
                                    ui.separator();
                                    for (ci, (col, tip)) in [
                                        ([250, 204, 21, 140], legend.yellow.as_str()),
                                        ([34, 197, 94, 140], legend.green.as_str()),
                                        ([56, 189, 248, 140], legend.cyan.as_str()),
                                        ([244, 63, 94, 140], legend.pink.as_str()),
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    {
                                        let (dr, dresp) = ui.allocate_exact_size(
                                            Vec2::splat(18.0),
                                            Sense::click(),
                                        );
                                        if dresp.hovered() {
                                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                                        }
                                        let dht = ctx.animate_bool_with_time(
                                            egui::Id::unique(("qb_hi_dot", ci)),
                                            dresp.hovered(),
                                            0.14,
                                        );
                                        let dot_col = Color32::from_rgb(col[0], col[1], col[2]);
                                        ui.painter().circle_filled(
                                            dr.center(),
                                            6.0 + dht * 1.4,
                                            dot_col,
                                        );
                                        if dht > 0.05 {
                                            ui.painter().circle_stroke(
                                                dr.center(),
                                                8.2,
                                                Stroke::new(1.4, dot_col.gamma_multiply(0.85 * dht)),
                                            );
                                        }
                                        if dresp
                                            .on_hover_text(format!("Highlight: {tip}"))
                                            .clicked()
                                        {
                                            tab.annotations.push(AnnotationItem::Highlight {
                                                page_index: sel_p,
                                                rects: sel_rects.clone(),
                                                color: col,
                                                quote: sel_text.clone(),
                                            });
                                            clear_sel = true;
                                        }
                                    }
                                    if ui.small_button("U").on_hover_text("Underline").clicked() {
                                        tab.annotations.push(AnnotationItem::Underline {
                                            page_index: sel_p,
                                            rects: sel_rects.clone(),
                                            color: [225, 29, 72, 240],
                                            quote: sel_text.clone(),
                                        });
                                        clear_sel = true;
                                    }
                                    if ui.small_button("S").on_hover_text("Strikethrough").clicked() {
                                        tab.annotations.push(AnnotationItem::Strikeout {
                                            page_index: sel_p,
                                            rects: sel_rects.clone(),
                                            color: [220, 38, 38, 240],
                                            quote: sel_text.clone(),
                                        });
                                        clear_sel = true;
                                    }
                                });
                            });
                    });
                quick_bar_rect = Some(area_resp.response.rect);
                if clear_sel {
                    tab.selection = None;
                }
            }
        }

        // Also clear text selection if user clicks anywhere outside the quick-action pill (canvas margin, toolbar, sidebar, etc.)
        if tab.selection.is_some()
            && ctx.input(|i| i.pointer.primary_clicked())
            && !ctx.input(|i| i.pointer.is_decidedly_dragging())
        {
            let clicked_pos = ctx.input(|i| i.pointer.interact_pos());
            let in_quick_bar = match (clicked_pos, quick_bar_rect) {
                (Some(p), Some(r)) => r.expand(6.0).contains(p),
                _ => false,
            };
            if !in_quick_bar {
                tab.selection = None;
            }
        }

        // Inline popup when placing Text Box or Sticky Note
        if let Some(mut ptb) = tab.pending_text_box.take() {
            let mut keep = true;
            let title = if ptb.is_sticky_note {
                "Add Sticky Note"
            } else {
                "Add Text Box"
            };
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(300.0);
                    let resp = ui.add(
                        egui::TextEdit::multiline(&mut ptb.input)
                            .desired_rows(3)
                            .desired_width(290.0)
                            .hint_text("Enter text..."),
                    );
                    resp.request_focus();
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Place on Page").strong().color(Color32::WHITE),
                                )
                                .fill(pal_bar.accent),
                            )
                            .clicked()
                            && !ptb.input.trim().is_empty()
                        {
                            if ptb.is_sticky_note {
                                tab.annotations.push(AnnotationItem::StickyNote {
                                    page_index: ptb.page_index,
                                    pos: ptb.pos,
                                    text: ptb.input.trim().to_string(),
                                    color: [250, 204, 21, 255],
                                });
                            } else {
                                tab.annotations.push(AnnotationItem::FreeText {
                                    page_index: ptb.page_index,
                                    pos: ptb.pos,
                                    text: ptb.input.trim().to_string(),
                                    color: [annot_color[0], annot_color[1], annot_color[2], 255],
                                    font_size: 13.0,
                                });
                            }
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                });
            if keep {
                tab.pending_text_box = Some(ptb);
            }
        }

        // Inline popup when editing an existing PDF text object
        let mut edit_cmd: Option<WorkerCmd> = None;
        if let Some(mut pte) = tab.pending_text_edit.take() {
            let mut keep = true;
            egui::Window::new("Edit PDF Text")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(360.0);
                    ui.label("Edit text directly in the PDF:");
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut pte.text).desired_width(350.0),
                    );
                    resp.request_focus();
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("Size:");
                        ui.add(egui::Slider::new(&mut pte.font_size, 6.0..=72.0));
                        ui.checkbox(&mut pte.bold, "Bold");
                    });
                    ui.horizontal(|ui| {
                        ui.label("Color:");
                        for (name, rgba) in [
                            ("Black", [20, 20, 24, 255]),
                            ("Navy", [30, 58, 138, 255]),
                            ("Crimson", [220, 38, 38, 255]),
                            ("Rust", [234, 88, 12, 255]),
                            ("Green", [22, 163, 74, 255]),
                        ] {
                            let active = pte.color[0..3] == rgba[0..3];
                            if ui.selectable_label(active, name).clicked() {
                                pte.color = rgba;
                            }
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Apply Edit").strong().color(Color32::WHITE),
                                )
                                .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                            || (resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        {
                            if pte.text.trim().is_empty() {
                                edit_cmd = Some(WorkerCmd::DeleteTextObject {
                                    doc_id: tab.id,
                                    page_index: pte.page_index,
                                    obj_index: pte.obj_index,
                                });
                            } else {
                                edit_cmd = Some(WorkerCmd::EditTextObject {
                                    doc_id: tab.id,
                                    page_index: pte.page_index,
                                    obj_index: pte.obj_index,
                                    new_text: pte.text.clone(),
                                    font_size: pte.font_size,
                                    color: pte.color,
                                    bold: pte.bold,
                                });
                            }
                            keep = false;
                        }
                        if ui.button("Delete Block").clicked() {
                            edit_cmd = Some(WorkerCmd::DeleteTextObject {
                                doc_id: tab.id,
                                page_index: pte.page_index,
                                obj_index: pte.obj_index,
                            });
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                });
            if keep {
                tab.pending_text_edit = Some(pte);
            }
        }

        // Focus Reading Ruler dimming bands above & below pointer
        if focus_ruler {
            if let Some(ppos) = ctx.pointer_hover_pos() {
                let vr = ui.clip_rect();
                if vr.contains(ppos) {
                    let band_half = 24.0;
                    let dim = Color32::from_black_alpha(115);
                    let fg = ctx.layer_painter(egui::LayerId::new(
                        egui::Order::Foreground,
                        egui::Id::unique("focus_ruler_layer"),
                    ));
                    let top_r = Rect::from_min_max(
                        vr.min,
                        Pos2::new(vr.max.x, (ppos.y - band_half).max(vr.min.y)),
                    );
                    let bot_r = Rect::from_min_max(
                        Pos2::new(vr.min.x, (ppos.y + band_half).min(vr.max.y)),
                        vr.max,
                    );
                    fg.rect_filled(top_r, CornerRadius::ZERO, dim);
                    fg.rect_filled(bot_r, CornerRadius::ZERO, dim);
                    fg.line_segment(
                        [Pos2::new(vr.min.x, top_r.max.y), Pos2::new(vr.max.x, top_r.max.y)],
                        Stroke::new(1.0, pal_bar.accent.gamma_multiply(0.65)),
                    );
                    fg.line_segment(
                        [Pos2::new(vr.min.x, bot_r.min.y), Pos2::new(vr.max.x, bot_r.min.y)],
                        Stroke::new(1.0, pal_bar.accent.gamma_multiply(0.65)),
                    );
                }
            }
        }

        // Draw crisp Windows-style Autoscroll Compass Indicator when middle-click autoscroll is active
        if let Some(anchor) = middle_anchor {
            let fg = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("middle_autoscroll_compass"),
            ));
            let r = 15.0f32;
            fg.circle_filled(anchor, r, pal_bar.card_bg.gamma_multiply(0.95));
            fg.circle_stroke(anchor, r, Stroke::new(1.5, pal_bar.accent));
            fg.circle_filled(anchor, 2.8, Color32::WHITE);
            let arrow_col = Color32::from_rgba_unmultiplied(240, 242, 248, 220);
            // Up & Down chevrons
            fg.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(anchor.x, anchor.y - 11.0),
                    Pos2::new(anchor.x - 3.5, anchor.y - 6.5),
                    Pos2::new(anchor.x + 3.5, anchor.y - 6.5),
                ],
                arrow_col,
                Stroke::NONE,
            ));
            fg.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(anchor.x, anchor.y + 11.0),
                    Pos2::new(anchor.x - 3.5, anchor.y + 6.5),
                    Pos2::new(anchor.x + 3.5, anchor.y + 6.5),
                ],
                arrow_col,
                Stroke::NONE,
            ));
            if max_scroll_x > 1.0 {
                // Left & Right chevrons when horizontally scrollable
                fg.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(anchor.x - 11.0, anchor.y),
                        Pos2::new(anchor.x - 6.5, anchor.y - 3.5),
                        Pos2::new(anchor.x - 6.5, anchor.y + 3.5),
                    ],
                    arrow_col,
                    Stroke::NONE,
                ));
                fg.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(anchor.x + 11.0, anchor.y),
                        Pos2::new(anchor.x + 6.5, anchor.y - 3.5),
                        Pos2::new(anchor.x + 6.5, anchor.y + 3.5),
                    ],
                    arrow_col,
                    Stroke::NONE,
                ));
            }
        }

        let _ = scroll_out;
        let doc_id = tab.id;
        let rot_steps = tab.rotation_steps;
        self.active_measure = active_measure;
        self.middle_autoscroll_anchor = middle_anchor;
        self.middle_press_start = middle_press_start;
        self.middle_dragging = middle_dragging;
        if let Some(cmd) = edit_cmd {
            let _ = self.engine.tx.send(cmd);
        }
        if let Some(p) = jump_target {
            tab.jump_to_page(p);
        }
        if let Some(p) = copy_text_page {
            let _ = self.engine.tx.send(WorkerCmd::ExtractPageText {
                doc_id,
                page_index: p,
            });
        }
        if let Some((sp, rect)) = snapshot_req {
            let _ = self.engine.tx.send(WorkerCmd::RenderSnapshot {
                doc_id,
                page_index: sp,
                norm_rect: rect,
                rotation_steps: rot_steps,
                dpi: 250,
                save_path: None,
            });
            self.active_tool = ActiveTool::Select;
        }
        if stamp_placed {
            self.active_tool = ActiveTool::Select;
        }
        if let Some(url) = open_url {
            print_win::open_url_in_browser(&url);
        }
        if let Some(txt) = translate_req {
            self.request_translation(txt);
        }
        if let Some(txt) = read_sel_req {
            let vid = self.config.default_voice_id.clone();
            let vname = audio::voice_by_id(&vid).display_label();
            match self.audio.speak(&txt, &vid) {
                Ok(()) => self.show_toast(format!("Reading selection ({vname})...")),
                Err(e) => self.show_toast(e),
            }
        }
        if let Some(vn_path) = toggle_vn_req {
            match self.audio.toggle_voice_note(&vn_path) {
                Ok(true) => self.show_toast("Playing voice note... (click pin again to stop)"),
                Ok(false) => self.show_toast("Stopped voice note"),
                Err(e) => self.show_toast(e),
            }
        }
        if let Some((vp, vpos)) = new_voice_pin {
            self.pending_voice_note = Some(PendingVoiceNote {
                page_index: vp,
                pos: vpos,
                label: String::new(),
            });
            self.active_tool = ActiveTool::Select;
        }
        if let Some(term) = define_req {
            self.request_definition(term);
        }
        if let Some((sp, txt)) = make_card_req {
            self.study_dock.open = true;
            self.study_dock.tab = StudyDockTab::Flashcards;
            self.study_dock.quiz_mode = false;
            self.study_dock.card_front_draft.clear();
            self.study_dock.card_back_draft = txt;
            self.study_dock.card_draft_page = sp;
            self.show_toast("Selection sent to Flashcard Studio — type your question!");
        }
        if let Some((sp, txt)) = send_notes_req {
            if let Some(tab) = self.tabs.get(self.active_tab) {
                let key = tab.path.to_string_lossy().to_string();
                let pad = self.config.scratchpads.entry(key).or_default();
                if !pad.notes.is_empty() && !pad.notes.ends_with('\n') {
                    pad.notes.push('\n');
                }
                pad.notes.push_str(&format!("- [p. {}] {}\n", sp + 1, txt.trim()));
                self.config.save();
                self.study_dock.open = true;
                self.study_dock.tab = StudyDockTab::Scratchpad;
                self.show_toast(format!("Sent selection to Study Scratchpad with [p. {}] link", sp + 1));
            }
        }
        if let Some(m) = toast_msg {
            self.show_toast(m);
        }
    }

    fn render_reflow_reader(&mut self, ui: &mut egui::Ui) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        if tab.pages.is_empty() {
            return;
        }
        let doc_id = tab.id;
        let p = tab.current_page.min(tab.pages.len() - 1);
        let page_count = tab.pages.len();

        if !self.reflow_text_cache.contains_key(&(doc_id, p))
            && !self.reflow_in_flight.contains(&(doc_id, p))
        {
            self.reflow_in_flight.insert((doc_id, p));
            let _ = self.engine.tx.send(WorkerCmd::ExtractReflowText {
                doc_id,
                page_index: p,
            });
        }

        let pal = self.config.theme.palette();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            ui.label(
                RichText::new(format!("Reflow Reader — Page {} / {}", p + 1, page_count))
                    .size(13.5)
                    .strong()
                    .color(pal.accent_soft),
            );
            ui.separator();
            if ui
                .add_enabled(p > 0, egui::Button::new("< Prev").small())
                .clicked()
            {
                tab.jump_to_page(p - 1);
            }
            if ui
                .add_enabled(p + 1 < page_count, egui::Button::new("Next >").small())
                .clicked()
            {
                tab.jump_to_page(p + 1);
            }
            ui.separator();
            ui.label("Font Size:");
            ui.add(egui::Slider::new(&mut self.reflow_font_size, 12.0..=32.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(16.0);
                if ui.button("Exit Reflow").clicked() {
                    self.reflow_mode = false;
                }
            });
        });
        ui.separator();

        ScrollArea::vertical()
            .id_salt(("reflow_scroll", doc_id, p))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(14.0);
                    Frame::new()
                        .fill(pal.card_bg)
                        .stroke(Stroke::new(1.0, pal.border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(36, 28))
                        .show(ui, |ui| {
                            ui.set_max_width(720.0);
                            if let Some(txt) = self.reflow_text_cache.get(&(doc_id, p)) {
                                if txt.trim().is_empty() {
                                    ui.label(
                                        RichText::new(
                                            "(No selectable text on this page — try Tools → OCR Page)",
                                        )
                                        .color(ui.visuals().weak_text_color()),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new(txt)
                                            .size(self.reflow_font_size)
                                            .color(ui.visuals().text_color()),
                                    );
                                }
                            } else {
                                ui.spinner();
                                ui.label("Extracting clean readable text...");
                            }
                        });
                    ui.add_space(24.0);
                });
            });
    }

    fn render_pinned_portal(&mut self, ctx: &egui::Context) {
        let Some((doc_id, mut page_idx)) = self.pinned_portal else {
            return;
        };
        let paper_theme = self.config.paper_theme;
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == doc_id) else {
            self.pinned_portal = None;
            return;
        };
        if tab.pages.is_empty() {
            self.pinned_portal = None;
            return;
        }
        let page_count = tab.pages.len();
        page_idx = page_idx.min(page_count - 1);

        let mut open = true;
        egui::Window::new(format!("Pinned Portal — Page {}", page_idx + 1))
            .open(&mut open)
            .resizable(true)
            .default_size([360.0, 460.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(page_idx > 0, egui::Button::new("<").small())
                        .clicked()
                    {
                        page_idx -= 1;
                    }
                    ui.label(format!("Page {} / {}", page_idx + 1, page_count));
                    if ui
                        .add_enabled(page_idx + 1 < page_count, egui::Button::new(">").small())
                        .clicked()
                    {
                        page_idx += 1;
                    }
                    if ui.small_button("Jump Here").clicked() {
                        tab.jump_to_page(page_idx);
                    }
                });
                ui.separator();

                let avail = ui.available_size();
                let pt = tab.rotated_size_pt(page_idx);
                let scale = ((avail.x - 8.0).max(80.0) / pt.x.max(1.0))
                    .min((avail.y - 8.0).max(80.0) / pt.y.max(1.0));
                let sz = Vec2::new((pt.x * scale).max(60.0), (pt.y * scale).max(60.0));

                let desired_px = ((sz.x * ctx.pixels_per_point()).round() as u32).clamp(256, 1600);
                let bucket_px = ((desired_px + 31) / 32) * 32;
                let needs_render = match tab.page_cache.get(&page_idx) {
                    Some(c) => {
                        c.rotation_steps != tab.rotation_steps
                            || c.paper_theme != paper_theme
                            || (c.rendered_width_px as i32 - bucket_px as i32).abs() > 96
                    }
                    None => true,
                };
                if needs_render
                    && tab.in_flight_pages.get(&page_idx)
                        != Some(&(bucket_px, tab.rotation_steps, paper_theme))
                {
                    tab.in_flight_pages
                        .insert(page_idx, (bucket_px, tab.rotation_steps, paper_theme));
                    let _ = self.engine.tx.send(WorkerCmd::RenderPage {
                        doc_id: tab.id,
                        page_index: page_idx,
                        width_px: bucket_px,
                        rotation_steps: tab.rotation_steps,
                        paper_theme,
                        is_thumbnail: false,
                    });
                }

                ui.centered_and_justified(|ui| {
                    if let Some(cached) = tab.page_cache.get_mut(&page_idx) {
                        tab.lru_clock += 1;
                        cached.last_used = tab.lru_clock;
                        ui.image((cached.handle.id(), sz));
                    } else {
                        ui.spinner();
                    }
                });
            });

        if open {
            self.pinned_portal = Some((doc_id, page_idx));
        } else {
            self.pinned_portal = None;
        }
    }

    fn render_command_palette(&mut self, ctx: &egui::Context) {
        if !self.command_palette_open {
            return;
        }
        let has_doc = !self.tabs.is_empty();
        let pal = self.config.theme.palette();
        let mut chosen_cmd: Option<String> = None;
        let mut jump_page: Option<usize> = None;
        let mut switch_theme: Option<ThemeMode> = None;
        let mut switch_paper: Option<PaperTheme> = None;
        let mut open = self.command_palette_open;

        egui::Window::new("Command Palette (Ctrl+K)")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 74.0))
            .show(ctx, |ui| {
                ui.set_min_width(460.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.command_palette_query)
                        .desired_width(450.0)
                        .hint_text("Type command, theme, TOC heading, or :42 to jump to page..."),
                );
                if self.focus_cmd_input {
                    resp.request_focus();
                    self.focus_cmd_input = false;
                }
                ui.add_space(6.0);

                let q = self.command_palette_query.trim().to_lowercase();
                let enter_pressed = ui.input(|i| i.key_pressed(Key::Enter));

                // Direct `:page` jump syntax
                if has_doc && q.starts_with(':') {
                    if let Ok(pnum) = q[1..].trim().parse::<usize>() {
                        let max_p = self.tabs[self.active_tab].pages.len();
                        if pnum >= 1 && pnum <= max_p {
                            let lbl = format!("Jump to Page {pnum} / {max_p}");
                            if ui.button(&lbl).clicked() || enter_pressed {
                                jump_page = Some(pnum - 1);
                            }
                        }
                    }
                }

                let commands: &[(&str, &str, bool)] = &[
                    ("open", "Open File (PDF, PPTX, ODP, DOCX, MD, TXT) — Ctrl+O", false),
                    ("notebook", "New Blank / Lined / Dotted / Grid Notebook PDF — Ctrl+N", false),
                    ("annotate_dock", "Toggle Floating Annotate & Study Tape Dock — A", true),
                    ("study_tape", "Active Recall Study Tape Tool (Cover & Peek Answers)", true),
                    ("study_notes", "Open Cornell / Markdown Study Scratchpad", true),
                    ("flashcards", "Open Flashcard Studio & Anki Export", false),
                    ("dictionary", "Open Academic Dictionary & Wikipedia Lookup", false),
                    ("folder_search", "Search Course Folder (Multi-PDF Library Search)", false),
                    ("cite", "Cite This Document (APA 7 / MLA 9 / IEEE / Chicago / BibTeX)", true),
                    ("legend", "Customize Highlight Color Meanings (Study Legend)", false),
                    ("translate_panel", "Toggle Built-in Bilingual Translator Panel", true),
                    ("translate_page", "Translate Current PDF Page", true),
                    ("zen", "Toggle Distraction-Free Zen Mode — F9", true),
                    ("ruler", "Toggle Focus Reading Ruler", true),
                    ("reflow", "Toggle Reflow / Text-Only Reader Mode", true),
                    ("portal", "Pin Current Page in Floating Portal Window", true),
                    ("ocr", "Run Built-in Windows OCR on Current Page", true),
                    ("aloud", "Read Current Page Aloud (Default Accent Voice)", true),
                    ("voices", "Voice & Accent Studio (Salman, Rajesh, Oliver, Liam...)", false),
                    ("updates", "Check for Updates", false),
                    ("voice_note", "Record & Pin Voice Note onto PDF Page", true),
                    ("diff", "Visual PDF Diff (Compare Two Revisions)", true),
                    ("table", "PDF Table Extractor (Drag Table → Excel TSV)", true),
                    ("measure", "Blueprint Distance Measurement Tool", true),
                    ("qr", "QR Code Generator & Vector Stamp", true),
                    ("paste_img", "Paste Image from Clipboard onto Page — Ctrl+V", true),
                    ("insert_img", "Insert Image File onto PDF Page", true),
                    ("nup", "N-Up Handout & Foldable Booklet Maker", true),
                    ("extract_imgs", "Extract All Embedded Images from PDF", true),
                    ("batch", "Open Batch Studio (Multi-File Queue)", false),
                    ("audit", "Audit Fonts, Links, Unblock Win11 Preview & Auto-Rename", true),
                    ("workspaces", "Manage Named Workspaces (Saved Tab Collections)", false),
                    ("compress", "Compress PDF File Size", true),
                    ("security", "Password Encrypt, Flatten, or Strip Metadata", true),
                    ("crop", "Crop Page Margins", true),
                    ("headers", "Add Headers, Footers & Page Numbers", true),
                    ("merge", "Merge Multiple PDFs", false),
                    ("slideshow", "Start Presenter Slideshow Mode — F5", true),
                    ("save", "Save PDF — Ctrl+S", true),
                    ("print", "Print PDF — Ctrl+P", true),
                ];

                let mut first_fired = false;
                ScrollArea::vertical().max_height(310.0).show(ui, |ui| {
                    for &(id, label, needs_doc) in commands {
                        if needs_doc && !has_doc {
                            continue;
                        }
                        if !q.is_empty() && !label.to_lowercase().contains(&q) && !id.contains(&q) {
                            continue;
                        }
                        let r = ui.add(
                            egui::Button::new(RichText::new(label).size(12.4))
                                .frame(false)
                                .min_size(Vec2::new(430.0, 24.0)),
                        );
                        if r.clicked() || (enter_pressed && !first_fired && !q.is_empty()) {
                            chosen_cmd = Some(id.to_string());
                            first_fired = true;
                        }
                    }

                    // Match TOC headings in current document
                    if has_doc && !q.is_empty() {
                        let tab = &self.tabs[self.active_tab];
                        for item in &tab.outline {
                            if item.title.to_lowercase().contains(&q) {
                                if let Some(pg) = item.page_index {
                                    let lbl = format!("TOC: {} (p.{})", item.title, pg + 1);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(lbl)
                                                    .size(12.2)
                                                    .color(pal.accent_soft),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        jump_page = Some(pg);
                                    }
                                }
                            }
                        }
                    }

                    // Match UI Themes & Paper Reading Themes
                    if !q.is_empty() {
                        for &mode in ThemeMode::ALL {
                            let lbl = format!("UI Theme: {}", mode.label());
                            if lbl.to_lowercase().contains(&q) {
                                if ui.button(&lbl).clicked() {
                                    switch_theme = Some(mode);
                                }
                            }
                        }
                        for &pt in PaperTheme::ALL {
                            let lbl = format!("Paper Theme: {}", pt.label());
                            if lbl.to_lowercase().contains(&q) {
                                if ui.button(&lbl).clicked() {
                                    switch_paper = Some(pt);
                                }
                            }
                        }
                    }
                });
            });

        if !open {
            self.command_palette_open = false;
        }
        if let Some(pg) = jump_page {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.jump_to_page(pg);
            }
            self.command_palette_open = false;
        }
        if let Some(mode) = switch_theme {
            self.config.theme = mode;
            apply_theme(ctx, mode);
            self.config.save();
            self.command_palette_open = false;
        }
        if let Some(pt) = switch_paper {
            self.config.paper_theme = pt;
            self.config.save();
            for tab in &mut self.tabs {
                tab.invalidate_renders();
                tab.in_flight_thumbs.clear();
            }
            self.command_palette_open = false;
        }
        if let Some(cmd) = chosen_cmd {
            self.command_palette_open = false;
            match cmd.as_str() {
                "open" => self.open_file_dialog(),
                "notebook" => self.notebook_dialog.open = true,
                "annotate_dock" => self.annotate_dock_open = !self.annotate_dock_open,
                "study_tape" => {
                    self.annotate_dock_open = true;
                    self.active_tool = ActiveTool::StudyTape;
                }
                "study_notes" => {
                    self.study_dock.open = true;
                    self.study_dock.tab = StudyDockTab::Scratchpad;
                }
                "flashcards" => {
                    self.study_dock.open = true;
                    self.study_dock.tab = StudyDockTab::Flashcards;
                }
                "dictionary" => {
                    self.study_dock.open = true;
                    self.study_dock.tab = StudyDockTab::Dictionary;
                }
                "folder_search" => self.folder_search_dialog.open = true,
                "cite" => self.open_citation_dialog(),
                "legend" => self.legend_dialog.open = true,
                "translate_panel" => {
                    self.study_dock.open = !self.study_dock.open;
                    self.study_dock.tab = StudyDockTab::Translate;
                }
                "translate_page" => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        self.study_dock.open = true;
                        self.study_dock.tab = StudyDockTab::Translate;
                        let _ = self.engine.tx.send(WorkerCmd::TranslatePageExtract {
                            doc_id: tab.id,
                            page_index: tab.current_page,
                        });
                    }
                }
                "zen" => self.zen_mode = !self.zen_mode,
                "ruler" => self.focus_ruler = !self.focus_ruler,
                "reflow" => self.reflow_mode = !self.reflow_mode,
                "portal" => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        self.pinned_portal = Some((tab.id, tab.current_page));
                    }
                }
                "ocr" => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        self.ocr_dialog.open = true;
                        self.ocr_dialog.loading = true;
                        self.ocr_dialog.page_index = tab.current_page;
                        let _ = self.engine.tx.send(WorkerCmd::RunOcrPage {
                            doc_id: tab.id,
                            page_index: tab.current_page,
                        });
                    }
                }
                "aloud" => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let _ = self.engine.tx.send(WorkerCmd::ReadAloudPage {
                            doc_id: tab.id,
                            page_index: tab.current_page,
                        });
                    }
                }
                "voices" => self.voice_dialog.open = true,
                "updates" => self.update_dialog.open = true,
                "voice_note" => {
                    self.annotate_dock_open = true;
                    self.active_tool = ActiveTool::VoiceNote;
                }
                "diff" => self.diff_dialog.open = true,
                "table" => self.active_tool = ActiveTool::TableExtract,
                "measure" => self.active_tool = ActiveTool::Measure,
                "qr" => self.qr_dialog.open = true,
                "paste_img" => self.paste_image_from_clipboard(),
                "insert_img" => self.insert_image_from_disk(),
                "nup" => self.nup_dialog.open = true,
                "extract_imgs" => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        if let Some(dest_dir) = rfd::FileDialog::new()
                            .set_title("Choose Output Folder for Extracted Embedded Images")
                            .pick_folder()
                        {
                            let _ = self.engine.tx.send(WorkerCmd::ExtractEmbeddedImages {
                                doc_id: tab.id,
                                dest_dir,
                            });
                        }
                    }
                }
                "batch" => self.batch_dialog.open = true,
                "audit" => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        self.audit_dialog.open = true;
                        self.audit_dialog.loading = true;
                        let _ = self
                            .engine
                            .tx
                            .send(WorkerCmd::AuditDocument { doc_id: tab.id });
                    }
                }
                "workspaces" => self.workspace_dialog.open = true,
                "compress" => self.compress_dialog.open = true,
                "security" => self.security_dialog.open = true,
                "crop" => self.crop_dialog.open = true,
                "headers" => self.header_footer_dialog.open = true,
                "merge" => self.merge_dialog.open = true,
                "slideshow" => self.toggle_slideshow(ctx),
                "save" => self.save_active_doc(false),
                "print" => self.start_native_print(),
                _ => {}
            }
        }
    }

    fn dispatch_dialog_actions(&mut self, ctx: &egui::Context, actions: Vec<DialogAction>) {
        for act in actions {
            match act {
                DialogAction::SaveAndUseSignature(sig) => {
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
                    self.config.signatures.push(sig);
                    self.config.save();
                    self.active_tool = ActiveTool::PlaceStamp(kind);
                    self.show_toast("Click anywhere on the PDF to place your signature");
                }
                DialogAction::UseExistingSignature(kind) => {
                    self.active_tool = ActiveTool::PlaceStamp(kind);
                    self.show_toast("Click anywhere on the PDF to place your signature");
                }
                DialogAction::DeleteSignature(idx) => {
                    if idx < self.config.signatures.len() {
                        self.config.signatures.remove(idx);
                        self.config.save();
                    }
                }
                DialogAction::RunMerge { files, dest } => {
                    let _ = self.engine.tx.send(WorkerCmd::MergePdfs {
                        paths: files,
                        dest_path: dest,
                    });
                    self.show_toast("Merging PDFs...");
                }
                DialogAction::RunExtract { pages, dest } => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let _ = self.engine.tx.send(WorkerCmd::ExtractPages {
                            doc_id: tab.id,
                            pages,
                            dest_path: dest,
                        });
                        self.show_toast("Extracting pages...");
                    }
                }
                DialogAction::RunSplit {
                    split_every,
                    dest_dir,
                } => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let base = tab
                            .path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("document")
                            .to_string();
                        let _ = self.engine.tx.send(WorkerCmd::SplitPdf {
                            doc_id: tab.id,
                            split_every,
                            dest_dir,
                            base_name: base,
                        });
                        self.show_toast("Splitting PDF...");
                    }
                }
                DialogAction::RunExportImages {
                    current_only,
                    dpi,
                    jpeg,
                    dest_dir,
                } => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let pages = if current_only {
                            vec![tab.current_page]
                        } else {
                            (0..tab.pages.len()).collect()
                        };
                        let base = tab
                            .path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("page")
                            .to_string();
                        let _ = self.engine.tx.send(WorkerCmd::ExportImages {
                            doc_id: tab.id,
                            pages,
                            dpi,
                            jpeg,
                            dest_dir,
                            base_name: base,
                        });
                        self.show_toast("Exporting page images...");
                    }
                }
                DialogAction::RunExportText { dest } => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let _ = self.engine.tx.send(WorkerCmd::ExportText {
                            doc_id: tab.id,
                            dest_path: dest,
                        });
                        self.show_toast("Exporting document text...");
                    }
                }
                DialogAction::RunWatermark(spec) => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let _ = self.engine.tx.send(WorkerCmd::ApplyWatermark {
                            doc_id: tab.id,
                            spec,
                        });
                    }
                }
                DialogAction::UpdateFormField {
                    page_index,
                    field_name,
                    value,
                } => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let _ = self.engine.tx.send(WorkerCmd::UpdateFormField {
                            doc_id: tab.id,
                            page_index,
                            field_name,
                            value,
                        });
                    }
                }
                DialogAction::RunCompress {
                    dpi,
                    jpeg_quality,
                    dest,
                } => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let _ = self.engine.tx.send(WorkerCmd::CompressPdf {
                            doc_id: tab.id,
                            dpi,
                            jpeg_quality,
                            dest_path: dest,
                        });
                        self.show_toast("Compressing PDF...");
                    }
                }
                DialogAction::RunCrop { all_pages, margins } => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let pages = if all_pages {
                            (0..tab.pages.len()).collect()
                        } else {
                            vec![tab.current_page]
                        };
                        let _ = self.engine.tx.send(WorkerCmd::CropPages {
                            doc_id: tab.id,
                            pages,
                            margins,
                        });
                    }
                }
                DialogAction::RunHeadersFooters(spec) => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let _ = self.engine.tx.send(WorkerCmd::AddHeadersFooters {
                            doc_id: tab.id,
                            spec,
                        });
                    }
                }
                DialogAction::RunFlatten => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let _ = self.engine.tx.send(WorkerCmd::FlattenDocument {
                            doc_id: tab.id,
                        });
                    }
                }
                DialogAction::RunStripMetadata => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let _ = self.engine.tx.send(WorkerCmd::StripMetadata {
                            doc_id: tab.id,
                        });
                    }
                }
                DialogAction::RunEncryptSave {
                    user_password,
                    owner_password,
                    dest,
                } => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let _ = self.engine.tx.send(WorkerCmd::EncryptSavePdf {
                            doc_id: tab.id,
                            dest_path: dest,
                            user_password,
                            owner_password,
                            annotations: tab.annotations.clone(),
                        });
                        self.show_toast("Encrypting and saving protected PDF...");
                    }
                }
                DialogAction::SpeakText(text) => {
                    let vid = self.config.default_voice_id.clone();
                    let vname = audio::voice_by_id(&vid).display_label();
                    match self.audio.speak(&text, &vid) {
                        Ok(()) => self.show_toast(format!("Reading aloud ({vname})...")),
                        Err(e) => self.show_toast(e),
                    }
                }
                DialogAction::SpeakWithVoice { text, voice_id } => {
                    let vname = audio::voice_by_id(&voice_id).display_label();
                    match self.audio.speak(&text, &voice_id) {
                        Ok(()) => self.show_toast(format!("Speaking ({vname})...")),
                        Err(e) => self.show_toast(e),
                    }
                }
                DialogAction::StopSpeaking => {
                    self.audio.stop_tts();
                    self.show_toast("Stopped reading aloud");
                }
                DialogAction::SetDefaultVoice(vid) => {
                    let vname = audio::voice_by_id(&vid).display_label();
                    self.config.default_voice_id = vid;
                    self.config.save();
                    self.show_toast(format!("Default voice set to {vname}"));
                }
                DialogAction::SaveVoiceConfig => {
                    self.config.save();
                }
                DialogAction::CheckForUpdates => {
                    if let Some(norm) = updater::normalize_github_repo(&self.config.update_github_repo) {
                        self.config.update_github_repo = norm;
                        self.config.save();
                    }
                    self.updater.check_for_updates(
                        &self.config.update_github_repo,
                        self.config.update_include_prereleases,
                        false,
                    );
                }
                DialogAction::DownloadUpdate(rel) => {
                    self.updater.download_update(rel);
                }
                DialogAction::CancelUpdateDownload => {
                    self.updater.cancel_download();
                    self.show_toast("Update download cancelled");
                }
                DialogAction::InstallUpdateAndRestart(installer_path) => {
                    self.config.last_open_files = self.tabs.iter().map(|t| t.path.clone()).collect();
                    self.config.save();
                    match self.updater.launch_installer_and_restart(&installer_path) {
                        Ok(()) => {
                            self.show_toast("Installing update & restarting Rust PDF...");
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        Err(e) => self.show_toast(e),
                    }
                }
                DialogAction::BrowseLocalUpdateInstaller => {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("Select Rust PDF Setup Installer (.exe)")
                        .add_filter("Windows Installer", &["exe"])
                        .pick_file()
                    {
                        self.updater.prepare_local_installer(path);
                    }
                }
                DialogAction::SaveUpdateConfig => {
                    if let Some(norm) = updater::normalize_github_repo(&self.config.update_github_repo) {
                        self.config.update_github_repo = norm;
                    }
                    self.config.save();
                    self.show_toast("Update settings saved");
                }
                DialogAction::OpenExternalUrl(url) => {
                    ctx.open_url(egui::OpenUrl::new_tab(url));
                }
                DialogAction::TranslateText(text) => {
                    self.request_translation(text);
                }
                DialogAction::TranslateCurrentPage => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let _ = self.engine.tx.send(WorkerCmd::TranslatePageExtract {
                            doc_id: tab.id,
                            page_index: tab.current_page,
                        });
                    }
                }
                DialogAction::PinTranslationAsNote(text) => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let page_index = tab.current_page;
                        tab.annotations.push(AnnotationItem::StickyNote {
                            page_index,
                            pos: [0.88, 0.14],
                            text,
                            color: [56, 189, 248, 255],
                        });
                        tab.redo_stack.clear();
                        self.show_toast("Pinned translation as Sticky Note on current page!");
                    }
                }
                DialogAction::SaveTranslatorConfig => {
                    self.config.save();
                }
                DialogAction::RunCreateNotebook { style, pages, dest } => {
                    let _ = self.engine.tx.send(WorkerCmd::CreateNotebookPdf {
                        style,
                        page_count: pages,
                        dest_path: dest,
                    });
                    self.show_toast("Creating Notebook PDF...");
                }
                DialogAction::RunNUp { layout, dest } => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let _ = self.engine.tx.send(WorkerCmd::CreateNUpOrBooklet {
                            doc_id: tab.id,
                            layout,
                            dest_path: dest,
                        });
                        self.show_toast("Generating N-Up / Booklet PDF...");
                    }
                }
                DialogAction::PlaceQrCode {
                    data,
                    side,
                    modules,
                } => {
                    self.active_tool = ActiveTool::PlaceQr {
                        data,
                        side,
                        modules,
                    };
                    self.show_toast("Click anywhere on the PDF page to place your QR code");
                }
                DialogAction::RunComparePage {
                    other_path,
                    page_index,
                } => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        let _ = self.engine.tx.send(WorkerCmd::ComparePdfs {
                            doc_id: tab.id,
                            other_path,
                            page_index,
                        });
                    }
                }
                DialogAction::RunBatch {
                    files,
                    op,
                    dest_dir,
                } => {
                    let count = files.len();
                    let _ = self.engine.tx.send(WorkerCmd::RunBatch {
                        files,
                        op,
                        dest_dir,
                    });
                    self.show_toast(format!("Running Batch Studio on {count} file(s)..."));
                }
                DialogAction::RunUnblockCurrent => {
                    if let Some(tab) = self.tabs.get(self.active_tab) {
                        match v4_tools::unblock_downloaded_file(&tab.path) {
                            Ok(true) => self.show_toast(
                                "Unblocked! Windows 11 File Explorer PDF preview restored.",
                            ),
                            Ok(false) => {
                                self.show_toast("File is already unblocked (no Mark-of-the-Web).")
                            }
                            Err(e) => self.show_toast(e),
                        }
                    }
                }
                DialogAction::RunSmartRename(new_name) => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        if let Some(parent) = tab.path.parent() {
                            let target = parent.join(&new_name);
                            if target == tab.path {
                                self.show_toast("File already has that clean name");
                            } else if target.exists() {
                                self.show_toast("A file with that name already exists");
                            } else {
                                match std::fs::rename(&tab.path, &target) {
                                    Ok(()) => {
                                        tab.path = target.clone();
                                        tab.title = new_name.clone();
                                        self.show_toast(format!("Renamed to {new_name}"));
                                    }
                                    Err(e) => self.show_toast(format!("Rename failed: {e}")),
                                }
                            }
                        }
                    }
                }
                DialogAction::SaveWorkspace(name) => {
                    let files: Vec<PathBuf> = self.tabs.iter().map(|t| t.path.clone()).collect();
                    if !files.is_empty() {
                        self.config.workspaces.retain(|w| w.name != name);
                        self.config.workspaces.push(NamedWorkspace {
                            name: name.clone(),
                            files,
                        });
                        self.config.save();
                        self.show_toast(format!("Saved workspace \"{name}\""));
                    }
                }
                DialogAction::OpenWorkspace(idx) => {
                    if let Some(ws) = self.config.workspaces.get(idx).cloned() {
                        for p in ws.files {
                            if p.exists() {
                                self.open_path(p);
                            }
                        }
                        self.show_toast(format!("Opened workspace \"{}\"", ws.name));
                    }
                }
                DialogAction::DeleteWorkspace(idx) => {
                    if idx < self.config.workspaces.len() {
                        self.config.workspaces.remove(idx);
                        self.config.save();
                    }
                }
                DialogAction::DefineTerm(term) => {
                    self.request_definition(term);
                }
                DialogAction::AddFlashcard {
                    front,
                    back,
                    page_index,
                } => {
                    let doc_title = self
                        .tabs
                        .get(self.active_tab)
                        .map(|t| t.title.clone())
                        .unwrap_or_else(|| "Study Deck".to_string());
                    let id = self.next_card_id;
                    self.next_card_id += 1;
                    self.config.flashcards.push(Flashcard {
                        id,
                        front,
                        back,
                        page_index,
                        doc_title,
                        box_level: 0,
                    });
                    self.config.save();
                    self.show_toast("Added flashcard to Study Deck!");
                }
                DialogAction::RateFlashcard { id, box_level } => {
                    if let Some(c) = self.config.flashcards.iter_mut().find(|c| c.id == id) {
                        c.box_level = box_level;
                        self.config.save();
                    }
                }
                DialogAction::DeleteFlashcard(id) => {
                    self.config.flashcards.retain(|c| c.id != id);
                    self.config.save();
                }
                DialogAction::JumpToPage(p) => {
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.jump_to_page(p);
                    }
                }
                DialogAction::ScratchpadChanged => {
                    self.config.save();
                }
                DialogAction::SaveColorLegend => {
                    self.config.save();
                }
                DialogAction::RunFolderSearch { folder, query } => {
                    self.folder_search_dialog.search_id =
                        self.folder_search_dialog.search_id.wrapping_add(1);
                    self.folder_search_dialog.searching = true;
                    self.folder_search_dialog.scanned_files = 0;
                    self.folder_search_dialog.hits.clear();
                    let _ = self.engine.tx.send(WorkerCmd::SearchFolder {
                        folder,
                        query,
                        search_id: self.folder_search_dialog.search_id,
                    });
                }
                DialogAction::OpenFileAtPage { path, page_index } => {
                    if let Some(existing) = self.tabs.iter().position(|t| t.path == path) {
                        self.active_tab = existing;
                        self.tabs[existing].jump_to_page(page_index);
                    } else {
                        let doc_id = self.next_doc_id;
                        self.next_doc_id += 1;
                        self.tabs
                            .push(DocumentTab::new(doc_id, path.clone(), page_index));
                        self.active_tab = self.tabs.len() - 1;
                        let _ = self.engine.tx.send(WorkerCmd::Open {
                            doc_id,
                            path,
                            password: None,
                        });
                    }
                }
            }
        }
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        let mut actions: Vec<DialogAction> = Vec::new();

        dialogs::show_signature_studio(
            ctx,
            &mut self.sig_studio,
            &self.config.signatures,
            &mut actions,
        );
        dialogs::show_merge_dialog(ctx, &mut self.merge_dialog, &mut actions);
        dialogs::show_export_dialog(ctx, &mut self.export_dialog, &mut actions);
        dialogs::show_watermark_dialog(ctx, &mut self.watermark_dialog, &mut actions);
        dialogs::show_ocr_dialog(ctx, &mut self.ocr_dialog, &mut actions);
        dialogs::show_compress_dialog(ctx, &mut self.compress_dialog, &mut actions);
        dialogs::show_crop_dialog(ctx, &mut self.crop_dialog, &mut actions);
        dialogs::show_header_footer_dialog(ctx, &mut self.header_footer_dialog, &mut actions);
        dialogs::show_security_dialog(ctx, &mut self.security_dialog, &mut actions);
        dialogs::show_notebook_dialog(ctx, &mut self.notebook_dialog, &mut actions);
        dialogs::show_nup_dialog(ctx, &mut self.nup_dialog, &mut actions);
        dialogs::show_qr_dialog(ctx, &mut self.qr_dialog, &mut actions);
        dialogs::show_batch_dialog(ctx, &mut self.batch_dialog, &mut actions);
        dialogs::show_citation_dialog(ctx, &mut self.citation_dialog);
        dialogs::show_folder_search_dialog(ctx, &mut self.folder_search_dialog, &mut actions);
        dialogs::show_color_legend_dialog(
            ctx,
            &mut self.legend_dialog,
            &mut self.config.color_legend,
            &mut actions,
        );
        dialogs::show_voice_dialog(
            ctx,
            &mut self.voice_dialog,
            &mut self.config.default_voice_id,
            &mut self.config.source_voice_id,
            &mut self.config.translated_voice_id,
            self.audio.is_speaking(),
            &mut actions,
        );
        let upd_status = self.updater.status();
        dialogs::show_updates_dialog(
            ctx,
            &mut self.update_dialog,
            &mut self.config.update_auto_check,
            &upd_status,
            &mut actions,
        );
        dialogs::show_workspace_dialog(
            ctx,
            &mut self.workspace_dialog,
            &self.config.workspaces,
            self.tabs.len(),
            &mut actions,
        );

        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            let cur_pages = tab.pages.len();
            let fallback_stem = tab
                .path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Document");
            let suggested_name =
                v4_tools::suggest_clean_filename(tab.metadata.title.as_deref(), fallback_stem);
            dialogs::show_visual_diff_dialog(ctx, &mut self.diff_dialog, cur_pages, &mut actions);
            dialogs::show_audit_dialog(ctx, &mut self.audit_dialog, &suggested_name, &mut actions);
            dialogs::show_split_extract_dialog(
                ctx,
                &mut self.split_dialog,
                cur_pages,
                &mut actions,
            );
            dialogs::show_form_fields_dialog(
                ctx,
                &mut self.show_forms_modal,
                &mut tab.form_fields,
                &mut actions,
            );
            dialogs::show_info_stats_dialog(
                ctx,
                &mut self.show_info_modal,
                &tab.title,
                &tab.path.display().to_string(),
                &format_bytes(tab.file_size),
                cur_pages,
                &tab.metadata,
                tab.stats.as_ref(),
            );
        }

        self.dispatch_dialog_actions(ctx, actions);

        // Voice Note Recorder popup modal
        if let Some(mut pvn) = self.pending_voice_note.take() {
            let mut keep = true;
            let mut rec_toast: Option<String> = None;
            let is_rec = self.voice_recorder.is_recording();
            if is_rec {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
            egui::Window::new("Record Voice Note")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(320.0);
                    ui.horizontal(|ui| {
                        ui.label("Label:");
                        ui.add(
                            egui::TextEdit::singleline(&mut pvn.label)
                                .hint_text("e.g. Professor exam hint...")
                                .desired_width(250.0),
                        );
                    });
                    ui.add_space(10.0);
                    ui.vertical_centered(|ui| {
                        if is_rec {
                            let secs = self.voice_recorder.elapsed_secs();
                            let mins = (secs / 60.0).floor() as u32;
                            let rem = (secs % 60.0).floor() as u32;
                            ui.label(
                                RichText::new(format!("REC  {:02}:{:02}", mins, rem))
                                    .size(20.0)
                                    .strong()
                                    .color(Color32::from_rgb(239, 68, 68)),
                            );
                        } else {
                            ui.label(
                                RichText::new("Press Record to capture a voice memo pinned to this page")
                                    .size(12.0)
                                    .color(ui.visuals().weak_text_color()),
                            );
                        }
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if !is_rec {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Start Recording")
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(220, 38, 38)),
                                )
                                .clicked()
                            {
                                if let Err(e) = self.voice_recorder.start() {
                                    rec_toast = Some(e);
                                }
                            }
                        } else if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Stop & Pin to Page")
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(ui.visuals().selection.bg_fill),
                            )
                            .clicked()
                        {
                            match self.voice_recorder.stop_and_save() {
                                Ok((wav_path, dur)) => {
                                    let vn_acc = self.config.theme.palette().accent;
                                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                                        let lbl = if pvn.label.trim().is_empty() {
                                            format!("Voice Note (p.{})", pvn.page_index + 1)
                                        } else {
                                            pvn.label.trim().to_string()
                                        };
                                        tab.annotations.push(AnnotationItem::VoiceNote {
                                            page_index: pvn.page_index,
                                            pos: pvn.pos,
                                            label: lbl,
                                            audio_path: wav_path,
                                            duration_secs: dur,
                                            color: [vn_acc.r(), vn_acc.g(), vn_acc.b(), 255],
                                        });
                                        tab.redo_stack.clear();
                                    }
                                    rec_toast = Some(format!(
                                        "Pinned voice note ({:.0}s) — click badge anytime to play!",
                                        dur
                                    ));
                                    keep = false;
                                }
                                Err(e) => {
                                    rec_toast = Some(e);
                                    keep = false;
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.voice_recorder.cancel();
                            keep = false;
                        }
                    });
                });
            if let Some(m) = rec_toast {
                self.show_toast(m);
            }
            if keep {
                self.pending_voice_note = Some(pvn);
            }
        }

        // Password prompt modal
        if let Some(mut prompt) = self.password_prompt.take() {
            let mut keep_open = true;
            let mut submit = false;
            let mut cancel = false;

            egui::Window::new("Password Protected PDF")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(320.0);
                    ui.label(format!(
                        "Enter password to open \"{}\":",
                        prompt
                            .path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Document.pdf")
                    ));
                    if prompt.wrong_password {
                        ui.label(
                            RichText::new("Incorrect password. Please try again.")
                                .color(ui.visuals().hyperlink_color)
                                .size(12.0),
                        );
                    }
                    ui.add_space(6.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut prompt.input)
                            .password(true)
                            .desired_width(f32::INFINITY),
                    );
                    resp.request_focus();
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        submit = true;
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Unlock").clicked() {
                            submit = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });

            if submit {
                let _ = self.engine.tx.send(WorkerCmd::Open {
                    doc_id: prompt.doc_id,
                    path: prompt.path.clone(),
                    password: Some(prompt.input.clone()),
                });
                keep_open = false;
            } else if cancel {
                if let Some(idx) = self.tabs.iter().position(|t| t.id == prompt.doc_id) {
                    self.close_tab(idx);
                }
                keep_open = false;
            }

            if keep_open {
                self.password_prompt = Some(prompt);
            }
        }

        // Smooth animated theme-synced Toast notification
        let toast_active = self.toast.as_ref().is_some_and(|t| Instant::now() < t.expires);
        let toast_t = ctx.animate_bool_with_time(
            egui::Id::unique("rust_pdf_toast_anim"),
            toast_active,
            0.20,
        );
        if let Some(toast) = &self.toast {
            if Instant::now() < toast.expires {
                let pal_t = self.config.theme.palette();
                let y_off = -24.0 - 16.0 * toast_t;
                egui::Area::new(egui::Id::unique("rust_pdf_toast"))
                    .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, y_off))
                    .show(ctx, |ui| {
                        Frame::new()
                            .fill(pal_t.card_bg.gamma_multiply(0.98))
                            .stroke(Stroke::new(1.1, pal_t.accent.gamma_multiply(0.85)))
                            .corner_radius(CornerRadius::same(10))
                            .shadow(egui::Shadow {
                                offset: [0, 6],
                                blur: 18,
                                spread: 0,
                                color: Color32::from_black_alpha(if pal_t.is_dark { 120 } else { 36 }),
                            })
                            .inner_margin(Margin::symmetric(14, 8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (dot_r, _) =
                                        ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                    ui.painter().circle_filled(dot_r.center(), 3.8, pal_t.accent);
                                    ui.label(
                                        RichText::new(&toast.message)
                                            .size(12.4)
                                            .color(pal_t.text_color),
                                    );
                                });
                            });
                    });
                ctx.request_repaint_after(Duration::from_millis(200));
            } else {
                self.toast = None;
            }
        }
    }
}

impl eframe::App for RustPdfApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Poll single-instance IPC pipe for newly double-clicked files from Windows Explorer
        let mut forwarded_any = false;
        while let Ok(paths) = self.ipc_rx.try_recv() {
            forwarded_any = true;
            for p in paths {
                self.open_path(p);
            }
        }
        if forwarded_any {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }

        self.poll_engine_events(&ctx);
        self.poll_translator_events();
        self.poll_dictionary_events();
        if let Some(aerr) = self.audio.take_error() {
            self.show_toast(aerr);
        }
        self.poll_auto_reload();
        self.poll_autosave_and_stats();
        self.handle_dropped_files(&ctx);
        self.handle_shortcuts(&ctx);

        if let Some(tab) = self.tabs.get(self.active_tab) {
            let dirty = if tab.dirty
                || tab.annotations.iter().any(|a| {
                    !matches!(
                        a,
                        AnnotationItem::StudyTape { .. } | AnnotationItem::VoiceNote { .. }
                    )
                })
            {
                "*"
            } else {
                ""
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
                "{}{} — Rust PDF",
                tab.title, dirty
            )));
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title("Rust PDF".to_string()));
        }

        if self.slideshow_mode && !self.tabs.is_empty() {
            self.render_slideshow_stage(ui, &ctx);
            self.render_modals(&ctx);
            return;
        }

        if !self.zen_mode {
            self.render_top_chrome(ui);
            self.render_search_bar(ui);
            self.render_status_bar(ui);
            self.render_sidebar(ui);
        }

        // Unified Right Study Dock: Translate | Notes (Cornell) | Flashcards | Dictionary
        let mut dock_actions = Vec::new();
        {
            let has_doc = !self.tabs.is_empty();
            let (doc_key, doc_title, cur_page) = if let Some(tab) = self.tabs.get(self.active_tab) {
                (
                    tab.path.to_string_lossy().to_string(),
                    tab.title.clone(),
                    tab.current_page,
                )
            } else {
                ("__global__".to_string(), "Study Notes".to_string(), 0)
            };
            let scratchpad = self
                .config
                .scratchpads
                .entry(doc_key)
                .or_insert_with(StudyScratchpad::default);
            dialogs::show_study_dock(
                ui,
                &mut self.study_dock,
                &mut self.translator_panel,
                &mut self.config.translator,
                &doc_title,
                cur_page,
                has_doc,
                scratchpad,
                &self.config.flashcards,
                &mut self.config.default_voice_id,
                &mut self.config.source_voice_id,
                &mut self.config.translated_voice_id,
                self.audio.is_speaking(),
                &mut dock_actions,
            );
        }
        if !dock_actions.is_empty() {
            self.dispatch_dialog_actions(ui.ctx(), dock_actions);
        }

        let pal = self.config.theme.palette();
        let canvas_bg = pal.canvas_bg;

        egui::CentralPanel::default()
            .frame(Frame::new().fill(canvas_bg).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                if let Some(err) = &self.engine_error {
                    ui.centered_and_justified(|ui| {
                        ui.label(RichText::new(err).color(pal.accent_soft).size(14.5));
                    });
                } else if self.tabs.is_empty() {
                    self.render_welcome(ui);
                } else {
                    self.render_document_viewport(ui, &ctx);
                }
            });

        if !self.zen_mode {
            self.render_floating_annotate_dock(&ctx);
        }

        if self.zen_mode {
            egui::Area::new(egui::Id::unique("zen_exit_pill"))
                .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-14.0, 12.0))
                .show(&ctx, |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Exit Zen (F9)")
                                    .size(11.5)
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgba_unmultiplied(24, 26, 34, 195))
                            .corner_radius(CornerRadius::same(6)),
                        )
                        .clicked()
                    {
                        self.zen_mode = false;
                    }
                });
        }

        self.render_pinned_portal(&ctx);
        self.render_command_palette(&ctx);
        self.render_modals(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.voice_recorder.cancel();
        self.audio.stop_all();
        self.config.last_open_files = self.tabs.iter().map(|t| t.path.clone()).collect();
        for tab in &self.tabs {
            student::save_autosave_draft(&tab.path, &tab.annotations);
            if !tab.pages.is_empty() {
                self.config
                    .record_recent(&tab.path, tab.current_page, tab.pages.len());
            }
        }
        self.config.save();
        let _ = self.engine.tx.send(WorkerCmd::Shutdown);
    }
}

fn image_stamp_key(png_bytes: &[u8], width: usize, height: usize) -> u64 {
    let mut h: u64 = 14695981039346656037;
    for &b in &[
        (png_bytes.len() & 0xff) as u8,
        ((png_bytes.len() >> 8) & 0xff) as u8,
        (width & 0xff) as u8,
        (height & 0xff) as u8,
    ] {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    for &b in png_bytes.iter().take(64) {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    for &b in png_bytes.iter().rev().take(32) {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

/// Resamples jittery raw mouse points and applies 3-pass Chaikin corner-cutting for Apple-Pencil-smooth curves.
fn smooth_ink_points(pts: &[Pos2], min_dist: f32) -> Vec<Pos2> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut filtered = Vec::with_capacity(pts.len());
    filtered.push(pts[0]);
    for &p in &pts[1..pts.len() - 1] {
        if (*filtered.last().unwrap() - p).length() >= min_dist {
            filtered.push(p);
        }
    }
    let last = *pts.last().unwrap();
    if (*filtered.last().unwrap() - last).length() > 0.35 {
        filtered.push(last);
    }
    if filtered.len() < 3 {
        return filtered;
    }
    // 3 Chaikin passes remove mouse jitter and produce buttery-smooth curves
    let mut cur = filtered;
    for _ in 0..3 {
        let mut next = Vec::with_capacity(cur.len() * 2);
        next.push(cur[0]);
        for w in cur.windows(2) {
            let p0 = w[0];
            let p1 = w[1];
            next.push(Pos2::new(p0.x * 0.75 + p1.x * 0.25, p0.y * 0.75 + p1.y * 0.25));
            next.push(Pos2::new(p0.x * 0.25 + p1.x * 0.75, p0.y * 0.25 + p1.y * 0.75));
        }
        next.push(*cur.last().unwrap());
        cur = next;
    }
    // Deduplicate near-identical consecutive points after subdivision
    let mut clean = Vec::with_capacity(cur.len());
    clean.push(cur[0]);
    for &p in &cur[1..] {
        if (*clean.last().unwrap() - p).length() >= 0.75 {
            clean.push(p);
        }
    }
    clean
}

/// Paints a non-folding, 1.2px GPU anti-aliased ribbon mesh with exact seamless rounded caps:
/// - Inner elbows pin cleanly so adjacent quads NEVER fold back over themselves (zero dark internal stripes!)
/// - A 1.2px transparent feather fringe around left/right edges & caps yields razor-smooth AA edges at any thickness!
fn paint_smooth_ribbon(
    painter: &egui::Painter,
    pts: &[Pos2],
    half_widths: &[f32],
    col: Color32,
) {
    if pts.len() < 2 || pts.len() != half_widths.len() {
        return;
    }
    let n = pts.len();
    let feather = 1.15f32;
    let col_zero = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 0);

    // 1. Compute smooth unit tangents & normals
    let mut normals = Vec::with_capacity(n);
    for i in 0..n {
        let dir = if i == 0 {
            pts[1] - pts[0]
        } else if i + 1 == n {
            pts[n - 1] - pts[n - 2]
        } else {
            let d0 = (pts[i] - pts[i - 1]).normalized();
            let d1 = (pts[i + 1] - pts[i]).normalized();
            let sum = d0 + d1;
            if sum.length_sq() > 1e-4 { sum } else { d1 }
        };
        let len = dir.length();
        let t = if len > 1e-4 { dir / len } else { Vec2::X };
        normals.push(Vec2::new(-t.y, t.x));
    }

    // 2. Compute left & right boundary vertices with anti-fold projection (prevents inner-elbow overlap stripes!)
    let mut left_pos = Vec::with_capacity(n);
    let mut right_pos = Vec::with_capacity(n);
    left_pos.push(pts[0] + normals[0] * half_widths[0]);
    right_pos.push(pts[0] - normals[0] * half_widths[0]);

    for i in 1..n {
        let seg = pts[i] - pts[i - 1];
        let seg_len = seg.length();
        let seg_dir = if seg_len > 1e-4 { seg / seg_len } else { Vec2::X };
        let cand_l = pts[i] + normals[i] * half_widths[i];
        let cand_r = pts[i] - normals[i] * half_widths[i];

        // If an inner boundary vertex moves backward relative to the stroke, pin it at the elbow!
        let lp = if (cand_l - left_pos[i - 1]).dot(seg_dir) < 0.0 {
            left_pos[i - 1]
        } else {
            cand_l
        };
        let rp = if (cand_r - right_pos[i - 1]).dot(seg_dir) < 0.0 {
            right_pos[i - 1]
        } else {
            cand_r
        };
        left_pos.push(lp);
        right_pos.push(rp);
    }

    let mut mesh = egui::Mesh::default();
    let push_v = |m: &mut egui::Mesh, pos: Pos2, c: Color32| -> u32 {
        let idx = m.vertices.len() as u32;
        m.vertices.push(egui::epaint::Vertex {
            pos,
            uv: egui::epaint::WHITE_UV,
            color: c,
        });
        idx
    };

    let mut l_in = Vec::with_capacity(n);
    let mut r_in = Vec::with_capacity(n);
    let mut l_aa = Vec::with_capacity(n);
    let mut r_aa = Vec::with_capacity(n);

    for i in 0..n {
        let n_out = normals[i];
        l_in.push(push_v(&mut mesh, left_pos[i], col));
        r_in.push(push_v(&mut mesh, right_pos[i], col));
        l_aa.push(push_v(&mut mesh, left_pos[i] + n_out * feather, col_zero));
        r_aa.push(push_v(&mut mesh, right_pos[i] - n_out * feather, col_zero));
    }

    // Core non-overlapping ribbon quads + 1.15px outer AA feather fringes
    for i in 0..(n - 1) {
        let l0 = l_in[i];
        let r0 = r_in[i];
        let l1 = l_in[i + 1];
        let r1 = r_in[i + 1];
        // Skip degenerate zero-area triangles when pinned at inner elbow
        if left_pos[i] != left_pos[i + 1] {
            mesh.indices.extend_from_slice(&[l0, r0, l1]);
            // Left outer AA feather quad
            mesh.indices
                .extend_from_slice(&[l0, l1, l_aa[i], l1, l_aa[i + 1], l_aa[i]]);
        }
        if right_pos[i] != right_pos[i + 1] {
            mesh.indices.extend_from_slice(&[r0, r1, l1]);
            // Right outer AA feather quad
            mesh.indices
                .extend_from_slice(&[r0, r_aa[i], r1, r1, r_aa[i], r_aa[i + 1]]);
        }
    }

    // Seamless rounded endcaps sharing exact start/end corner indices (ZERO overlap seam!)
    let add_seamless_cap = |m: &mut egui::Mesh,
                            start_corner_idx: u32,
                            start_aa_idx: u32,
                            start_pos: Pos2,
                            end_corner_idx: u32,
                            end_aa_idx: u32,
                            end_pos: Pos2,
                            out_dir: Vec2| {
        let center = Pos2::new(
            (start_pos.x + end_pos.x) * 0.5,
            (start_pos.y + end_pos.y) * 0.5,
        );
        let radius = (start_pos - center).length();
        if radius < 0.7 {
            return;
        }
        let a0 = (start_pos.y - center.y).atan2(start_pos.x - center.x);
        let a1 = (end_pos.y - center.y).atan2(end_pos.x - center.x);
        let mut da = a1 - a0;
        while da <= -std::f32::consts::PI {
            da += std::f32::consts::TAU;
        }
        while da > std::f32::consts::PI {
            da -= std::f32::consts::TAU;
        }
        let test_mid = a0 + da * 0.5;
        let test_vec = Vec2::new(test_mid.cos(), test_mid.sin());
        if test_vec.dot(out_dir) < 0.0 {
            da = if da >= 0.0 {
                da - std::f32::consts::TAU
            } else {
                da + std::f32::consts::TAU
            };
        }

        let center_idx = m.vertices.len() as u32;
        m.vertices.push(egui::epaint::Vertex {
            pos: center,
            uv: egui::epaint::WHITE_UV,
            color: col,
        });

        let steps = 10usize;
        let mut prev_in = start_corner_idx;
        let mut prev_aa = start_aa_idx;
        for s in 1..=steps {
            let (cur_in, cur_aa) = if s == steps {
                (end_corner_idx, end_aa_idx)
            } else {
                let ang = a0 + da * (s as f32 / steps as f32);
                let dir = Vec2::new(ang.cos(), ang.sin());
                let pin = m.vertices.len() as u32;
                m.vertices.push(egui::epaint::Vertex {
                    pos: center + dir * radius,
                    uv: egui::epaint::WHITE_UV,
                    color: col,
                });
                let paa = m.vertices.len() as u32;
                m.vertices.push(egui::epaint::Vertex {
                    pos: center + dir * (radius + feather),
                    uv: egui::epaint::WHITE_UV,
                    color: col_zero,
                });
                (pin, paa)
            };
            m.indices.extend_from_slice(&[center_idx, prev_in, cur_in]);
            m.indices
                .extend_from_slice(&[prev_in, cur_in, prev_aa, cur_in, cur_aa, prev_aa]);
            prev_in = cur_in;
            prev_aa = cur_aa;
        }
    };

    let d_start = (pts[0] - pts[1]).normalized();
    let d_end = (pts[n - 1] - pts[n - 2]).normalized();
    add_seamless_cap(
        &mut mesh,
        l_in[0],
        l_aa[0],
        left_pos[0],
        r_in[0],
        r_aa[0],
        right_pos[0],
        d_start,
    );
    add_seamless_cap(
        &mut mesh,
        r_in[n - 1],
        r_aa[n - 1],
        right_pos[n - 1],
        l_in[n - 1],
        l_aa[n - 1],
        left_pos[n - 1],
        d_end,
    );

    painter.add(egui::Shape::mesh(mesh));
}

fn draw_ink_stroke(
    painter: &egui::Painter,
    pts: &[Pos2],
    color: [u8; 4],
    width_pt: f32,
    pen_kind: PenKind,
) {
    if pts.len() < 2 {
        return;
    }
    let min_dist = match pen_kind {
        PenKind::Highlighter => (width_pt * 0.40).clamp(5.5, 9.5),
        PenKind::Marker => (width_pt * 0.38).clamp(4.8, 8.5),
        PenKind::Fountain => 4.2,
        PenKind::Ballpoint | PenKind::Pencil => 3.8,
    };
    let smooth = smooth_ink_points(pts, min_dist);
    if smooth.len() < 2 {
        return;
    }
    match pen_kind {
        PenKind::Ballpoint => {
            let col = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]);
            let hw = vec![(width_pt * 0.5).max(0.75); smooth.len()];
            paint_smooth_ribbon(painter, &smooth, &hw, col);
        }
        PenKind::Fountain => {
            // Real 45-degree italic calligraphy nib: graceful thin upstrokes, rich bold downstrokes, subtle tapered tips!
            let col = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]);
            let nib_axis = Vec2::new(0.7071, -0.7071);
            let n = smooth.len();
            let mut hws = Vec::with_capacity(n);
            let mut prev_hw = width_pt * 0.36;
            for i in 0..n {
                let d = if i + 1 < n {
                    smooth[i + 1] - smooth[i]
                } else {
                    smooth[i] - smooth[i - 1]
                };
                let t = d.normalized();
                // Cross-product with 45-deg nib gives authentic calligraphy width variation
                let nib_factor = (t.x * nib_axis.y - t.y * nib_axis.x).abs().clamp(0.0, 1.0);
                // Smooth taper at very start & end of stroke
                let edge_taper = if n > 6 {
                    let s_t = (i as f32 / 3.0).min(1.0);
                    let e_t = ((n - 1 - i) as f32 / 3.0).min(1.0);
                    0.55 + 0.45 * s_t.min(e_t)
                } else {
                    1.0
                };
                let target = (width_pt * (0.22 + 0.52 * nib_factor) * edge_taper).max(0.55);
                let eased = prev_hw * 0.62 + target * 0.38;
                prev_hw = eased;
                hws.push(eased);
            }
            paint_smooth_ribbon(painter, &smooth, &hws, col);
        }
        PenKind::Marker => {
            let col = Color32::from_rgba_unmultiplied(
                color[0],
                color[1],
                color[2],
                color[3].min(225),
            );
            let hw = vec![(width_pt.max(4.0)) * 0.5; smooth.len()];
            paint_smooth_ribbon(painter, &smooth, &hw, col);
        }
        PenKind::Highlighter => {
            // Crisp readable translucent highlighter: caps alpha gently so dark text underneath stays sharp!
            let hi_alpha = ((color[3] as f32) * 0.85).round().clamp(32.0, 96.0) as u8;
            let col = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], hi_alpha);
            let hw = vec![(width_pt.max(10.0)) * 0.5; smooth.len()];
            paint_smooth_ribbon(painter, &smooth, &hw, col);
        }
        PenKind::Pencil => {
            // Clean refined anti-aliased graphite stroke (no jagged double-line ghosting)
            let core_a = color[3].min(195);
            let core_col = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], core_a);
            let hw = vec![(width_pt * 0.45).max(0.65); smooth.len()];
            paint_smooth_ribbon(painter, &smooth, &hw, core_col);
        }
    }
}

fn draw_study_tape(
    painter: &egui::Painter,
    sr: Rect,
    color: [u8; 4],
    revealed: bool,
    style: TapeStyle,
) {
    let col = Color32::from_rgb(color[0], color[1], color[2]);
    if revealed {
        painter.rect_filled(
            sr,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(color[0], color[1], color[2], 22),
        );
        painter.rect_stroke(
            sr,
            CornerRadius::same(6),
            Stroke::new(1.5, col.gamma_multiply(0.85)),
            egui::StrokeKind::Inside,
        );
        return;
    }

    let luma = 0.299 * color[0] as f32 + 0.587 * color[1] as f32 + 0.114 * color[2] as f32;
    let auto_text = if luma > 180.0 {
        Color32::from_rgb(24, 24, 30)
    } else {
        Color32::WHITE
    };
    let font_sz = (sr.height() * 0.40).clamp(9.0, 12.2);

    // Subtle elevation drop shadow common to all opaque study tapes
    painter.rect_filled(
        sr.translate(Vec2::new(0.0, 2.0)),
        CornerRadius::same(7),
        Color32::from_black_alpha(48),
    );

    match style {
        TapeStyle::Classic => {
            painter.rect_filled(sr, CornerRadius::same(7), col);
            let hi = Rect::from_min_max(
                sr.min,
                Pos2::new(sr.max.x, (sr.min.y + sr.height() * 0.30).min(sr.max.y)),
            );
            painter.rect_filled(hi, CornerRadius::same(7), Color32::from_white_alpha(28));
            painter.rect_stroke(
                sr,
                CornerRadius::same(7),
                Stroke::new(1.1, icons::lerp_color(col, Color32::BLACK, 0.22)),
                egui::StrokeKind::Inside,
            );
            if sr.width() >= 48.0 && sr.height() >= 18.0 {
                let pill_bg = if luma > 180.0 {
                    Color32::from_black_alpha(28)
                } else {
                    Color32::from_black_alpha(52)
                };
                let pill_r = Rect::from_center_size(
                    sr.center(),
                    Vec2::new(
                        (font_sz * 4.5).min(sr.width() - 8.0),
                        (font_sz + 6.0).min(sr.height() - 4.0),
                    ),
                );
                painter.rect_filled(pill_r, CornerRadius::same(99), pill_bg);
            }
            painter.text(
                sr.center(),
                egui::Align2::CENTER_CENTER,
                "PEEK",
                FontId::proportional(font_sz),
                auto_text,
            );
        }
        TapeStyle::Washi => {
            // Diagonal striped Washi study tape with crisp clipped stripes & paper tape ends
            let base = icons::lerp_color(col, Color32::WHITE, 0.10);
            painter.rect_filled(sr, CornerRadius::same(4), base);
            let clipped = painter.with_clip_rect(sr.shrink(1.0));
            let stripe_col = if luma > 180.0 {
                Color32::from_black_alpha(22)
            } else {
                Color32::from_white_alpha(32)
            };
            let step = 14.0f32;
            let h = sr.height();
            let mut x = sr.min.x - h;
            while x < sr.max.x + h {
                clipped.line_segment(
                    [Pos2::new(x, sr.max.y), Pos2::new(x + h, sr.min.y)],
                    Stroke::new(4.5, stripe_col),
                );
                x += step;
            }
            // Subtle tape end strips
            let end_col = Color32::from_white_alpha(36);
            painter.rect_filled(
                Rect::from_min_max(sr.min, Pos2::new((sr.min.x + 5.0).min(sr.max.x), sr.max.y)),
                CornerRadius::same(2),
                end_col,
            );
            painter.rect_filled(
                Rect::from_min_max(Pos2::new((sr.max.x - 5.0).max(sr.min.x), sr.min.y), sr.max),
                CornerRadius::same(2),
                end_col,
            );
            painter.rect_stroke(
                sr,
                CornerRadius::same(4),
                Stroke::new(1.1, icons::lerp_color(col, Color32::BLACK, 0.24)),
                egui::StrokeKind::Inside,
            );
            if sr.width() >= 48.0 && sr.height() >= 18.0 {
                let pill_r = Rect::from_center_size(
                    sr.center(),
                    Vec2::new(
                        (font_sz * 4.5).min(sr.width() - 12.0),
                        (font_sz + 6.0).min(sr.height() - 4.0),
                    ),
                );
                painter.rect_filled(pill_r, CornerRadius::same(99), col);
            }
            painter.text(
                sr.center(),
                egui::Align2::CENTER_CENTER,
                "PEEK",
                FontId::proportional(font_sz),
                auto_text,
            );
        }
        TapeStyle::Neon => {
            // Sleek dark opaque study card with glowing colored border & left neon bar
            let dark_card = Color32::from_rgb(28, 30, 42);
            painter.rect_filled(sr.expand(1.5), CornerRadius::same(8), col.gamma_multiply(0.22));
            painter.rect_filled(sr, CornerRadius::same(7), dark_card);
            let bar = Rect::from_min_max(
                Pos2::new(sr.min.x + 1.0, sr.min.y + 2.0),
                Pos2::new((sr.min.x + 5.5).min(sr.max.x), sr.max.y - 2.0),
            );
            painter.rect_filled(bar, CornerRadius::same(3), col);
            painter.rect_stroke(
                sr,
                CornerRadius::same(7),
                Stroke::new(1.5, col),
                egui::StrokeKind::Inside,
            );
            if sr.width() >= 48.0 && sr.height() >= 18.0 {
                let pill_r = Rect::from_center_size(
                    sr.center(),
                    Vec2::new(
                        (font_sz * 4.5).min(sr.width() - 14.0),
                        (font_sz + 6.0).min(sr.height() - 4.0),
                    ),
                );
                painter.rect_filled(pill_r, CornerRadius::same(99), col.gamma_multiply(0.22));
                painter.rect_stroke(
                    pill_r,
                    CornerRadius::same(99),
                    Stroke::new(1.0, col.gamma_multiply(0.7)),
                    egui::StrokeKind::Inside,
                );
            }
            painter.text(
                sr.center(),
                egui::Align2::CENTER_CENTER,
                "PEEK",
                FontId::proportional(font_sz),
                icons::lerp_color(col, Color32::WHITE, 0.35),
            );
        }
        TapeStyle::Dotted => {
            // Soft opaque pastel/vivid tape with clean tiled micro-dot pattern
            painter.rect_filled(sr, CornerRadius::same(7), col);
            let clipped = painter.with_clip_rect(sr.shrink(2.0));
            let dot_col = if luma > 180.0 {
                Color32::from_black_alpha(30)
            } else {
                Color32::from_white_alpha(45)
            };
            let step = 11.0f32;
            let mut y = sr.min.y + 5.5;
            let mut row = 0usize;
            while y < sr.max.y - 3.0 {
                let mut x = sr.min.x + 5.5 + if row % 2 == 1 { step * 0.5 } else { 0.0 };
                while x < sr.max.x - 3.0 {
                    clipped.circle_filled(Pos2::new(x, y), 1.4, dot_col);
                    x += step;
                }
                y += step;
                row += 1;
            }
            painter.rect_stroke(
                sr,
                CornerRadius::same(7),
                Stroke::new(1.1, icons::lerp_color(col, Color32::BLACK, 0.2)),
                egui::StrokeKind::Inside,
            );
            if sr.width() >= 48.0 && sr.height() >= 18.0 {
                let pill_r = Rect::from_center_size(
                    sr.center(),
                    Vec2::new(
                        (font_sz * 4.5).min(sr.width() - 8.0),
                        (font_sz + 6.0).min(sr.height() - 4.0),
                    ),
                );
                painter.rect_filled(pill_r, CornerRadius::same(99), col);
            }
            painter.text(
                sr.center(),
                egui::Align2::CENTER_CENTER,
                "PEEK",
                FontId::proportional(font_sz),
                auto_text,
            );
        }
        TapeStyle::Minimal => {
            // Ultra-clean matte opaque block with subtle center pill dot (zero text noise!)
            painter.rect_filled(sr, CornerRadius::same(7), col);
            painter.rect_stroke(
                sr,
                CornerRadius::same(7),
                Stroke::new(1.0, Color32::from_white_alpha(38)),
                egui::StrokeKind::Inside,
            );
            let bar_w = (sr.width() * 0.22).clamp(14.0, 34.0);
            let pill = Rect::from_center_size(sr.center(), Vec2::new(bar_w, 3.2));
            painter.rect_filled(
                pill,
                CornerRadius::same(99),
                auto_text.gamma_multiply(0.55),
            );
        }
    }
}

fn draw_page_annotations(
    painter: &egui::Painter,
    annotations: &[AnnotationItem],
    page_index: usize,
    rotation_steps: u8,
    page_rect: Rect,
    selected_idx: Option<usize>,
    accent: Color32,
    image_textures: &HashMap<u64, TextureHandle>,
    playing_vn: Option<&std::path::Path>,
) {
    for (ann_idx, ann) in annotations.iter().enumerate() {
        if ann.page_index() != page_index {
            continue;
        }
        match ann {
            AnnotationItem::Highlight { rects, color, .. } => {
                let fill = Color32::from_rgba_unmultiplied(
                    color[0],
                    color[1],
                    color[2],
                    color[3].min(115),
                );
                for &r in rects {
                    let sr = map_normalized_rect(r, rotation_steps, page_rect);
                    painter.rect_filled(sr, CornerRadius::same(2), fill);
                }
            }
            AnnotationItem::Underline { rects, color, .. } => {
                let col = Color32::from_rgb(color[0], color[1], color[2]);
                for &r in rects {
                    let sr = map_normalized_rect(r, rotation_steps, page_rect);
                    painter.line_segment(
                        [Pos2::new(sr.min.x, sr.max.y), Pos2::new(sr.max.x, sr.max.y)],
                        Stroke::new(2.0, col),
                    );
                }
            }
            AnnotationItem::Strikeout { rects, color, .. } => {
                let col = Color32::from_rgb(color[0], color[1], color[2]);
                for &r in rects {
                    let sr = map_normalized_rect(r, rotation_steps, page_rect);
                    let my = sr.center().y;
                    painter.line_segment(
                        [Pos2::new(sr.min.x, my), Pos2::new(sr.max.x, my)],
                        Stroke::new(2.0, col),
                    );
                }
            }
            AnnotationItem::Ink {
                strokes,
                color,
                width_pt,
                pen_kind,
                ..
            } => {
                for s in strokes {
                    if s.len() >= 2 {
                        let pts: Vec<Pos2> = s
                            .iter()
                            .map(|&pt| map_normalized_point(pt, rotation_steps, page_rect))
                            .collect();
                        draw_ink_stroke(painter, &pts, *color, *width_pt, *pen_kind);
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
                let p = map_normalized_point(*pos, rotation_steps, page_rect);
                let col = Color32::from_rgb(color[0], color[1], color[2]);
                painter.text(
                    p,
                    egui::Align2::LEFT_TOP,
                    text,
                    FontId::proportional(*font_size * (page_rect.width() / 612.0).clamp(0.7, 2.5)),
                    col,
                );
            }
            AnnotationItem::StickyNote { pos, color, .. } => {
                let p = map_normalized_point(*pos, rotation_steps, page_rect);
                let nr = Rect::from_center_size(p, Vec2::new(24.0, 24.0));
                let fill = Color32::from_rgb(color[0], color[1], color[2]);
                let fold_col = icons::lerp_color(fill, Color32::BLACK, 0.24);
                let ink_col = icons::lerp_color(fill, Color32::BLACK, 0.55);
                // Soft drop shadow
                painter.rect_filled(
                    nr.translate(Vec2::new(0.0, 2.0)),
                    CornerRadius::same(5),
                    Color32::from_black_alpha(55),
                );
                painter.rect_filled(nr, CornerRadius::same(5), fill);
                // Folded top-right corner accent
                let fold = vec![
                    Pos2::new(nr.max.x - 6.5, nr.min.y),
                    Pos2::new(nr.max.x, nr.min.y + 6.5),
                    Pos2::new(nr.max.x - 6.5, nr.min.y + 6.5),
                ];
                painter.add(egui::Shape::convex_polygon(fold, fold_col, Stroke::NONE));
                // Clean mini note lines
                for (y_off, w_frac) in [(9.0, 0.52), (13.0, 0.56), (17.0, 0.36)] {
                    painter.line_segment(
                        [
                            Pos2::new(nr.min.x + 5.0, nr.min.y + y_off),
                            Pos2::new(nr.min.x + 5.0 + nr.width() * w_frac, nr.min.y + y_off),
                        ],
                        Stroke::new(1.5, ink_col),
                    );
                }
                painter.rect_stroke(
                    nr,
                    CornerRadius::same(5),
                    Stroke::new(1.0, fold_col),
                    egui::StrokeKind::Inside,
                );
            }
            AnnotationItem::Shape {
                kind,
                start,
                end,
                color,
                width_pt,
                ..
            } => {
                let col = Color32::from_rgb(color[0], color[1], color[2]);
                let p0 = map_normalized_point(*start, rotation_steps, page_rect);
                let p1 = map_normalized_point(*end, rotation_steps, page_rect);
                match kind {
                    ShapeKind::Rectangle => {
                        painter.rect_stroke(
                            Rect::from_two_pos(p0, p1),
                            CornerRadius::ZERO,
                            Stroke::new(*width_pt, col),
                            egui::StrokeKind::Outside,
                        );
                    }
                    ShapeKind::Line => {
                        painter.line_segment([p0, p1], Stroke::new(*width_pt, col));
                    }
                    ShapeKind::Arrow => {
                        painter.line_segment([p0, p1], Stroke::new(*width_pt, col));
                        let v = p1 - p0;
                        let len = v.length().max(1.0);
                        let u = v / len;
                        let head = 12.0f32.min(len * 0.4);
                        for sign in [-1.0f32, 1.0f32] {
                            let ca = (sign * 0.5).cos();
                            let sa = (sign * 0.5).sin();
                            let wing = Vec2::new(u.x * ca - u.y * sa, u.x * sa + u.y * ca);
                            painter.line_segment([p1, p1 - wing * head], Stroke::new(*width_pt, col));
                        }
                    }
                }
            }
            AnnotationItem::Stamp { rect, kind, .. } => {
                let sr = map_normalized_rect(*rect, rotation_steps, page_rect);
                match kind {
                    StampKind::TextBadge { text, color } => {
                        let col = Color32::from_rgb(color[0], color[1], color[2]);
                        painter.rect_filled(
                            sr,
                            CornerRadius::same(4),
                            Color32::from_rgba_unmultiplied(color[0], color[1], color[2], 28),
                        );
                        painter.rect_stroke(
                            sr,
                            CornerRadius::same(4),
                            Stroke::new(2.0, col),
                            egui::StrokeKind::Inside,
                        );
                        painter.text(
                            sr.center(),
                            egui::Align2::CENTER_CENTER,
                            text,
                            FontId::proportional((sr.height() * 0.48).clamp(10.0, 26.0)),
                            col,
                        );
                    }
                    StampKind::SignatureDrawn { strokes, color } => {
                        let col = Color32::from_rgb(color[0], color[1], color[2]);
                        for s in strokes {
                            if s.len() >= 2 {
                                let pts: Vec<Pos2> = s
                                    .iter()
                                    .map(|pt| {
                                        Pos2::new(
                                            sr.min.x + pt[0] * sr.width(),
                                            sr.min.y + pt[1] * sr.height(),
                                        )
                                    })
                                    .collect();
                                painter.add(egui::Shape::line(pts, Stroke::new(2.0, col)));
                            }
                        }
                    }
                    StampKind::SignatureTyped { text, color } => {
                        let col = Color32::from_rgb(color[0], color[1], color[2]);
                        painter.text(
                            sr.center(),
                            egui::Align2::CENTER_CENTER,
                            text,
                            FontId::proportional((sr.height() * 0.62).clamp(12.0, 32.0)),
                            col,
                        );
                    }
                    StampKind::Checkmark { color } => {
                        let col = Color32::from_rgb(color[0], color[1], color[2]);
                        let pts = vec![
                            Pos2::new(sr.min.x + sr.width() * 0.15, sr.min.y + sr.height() * 0.52),
                            Pos2::new(sr.min.x + sr.width() * 0.42, sr.min.y + sr.height() * 0.80),
                            Pos2::new(sr.min.x + sr.width() * 0.85, sr.min.y + sr.height() * 0.18),
                        ];
                        painter.add(egui::Shape::line(pts, Stroke::new(2.6, col)));
                    }
                    StampKind::Cross { color } => {
                        let col = Color32::from_rgb(color[0], color[1], color[2]);
                        painter.line_segment(
                            [
                                Pos2::new(sr.min.x + sr.width() * 0.18, sr.min.y + sr.height() * 0.18),
                                Pos2::new(sr.min.x + sr.width() * 0.82, sr.min.y + sr.height() * 0.82),
                            ],
                            Stroke::new(2.6, col),
                        );
                        painter.line_segment(
                            [
                                Pos2::new(sr.min.x + sr.width() * 0.82, sr.min.y + sr.height() * 0.18),
                                Pos2::new(sr.min.x + sr.width() * 0.18, sr.min.y + sr.height() * 0.82),
                            ],
                            Stroke::new(2.6, col),
                        );
                    }
                }
            }
            AnnotationItem::ImageStamp {
                rect,
                png_bytes,
                width,
                height,
                ..
            } => {
                let sr = map_normalized_rect(*rect, rotation_steps, page_rect);
                let key = image_stamp_key(png_bytes, *width, *height);
                if let Some(tex) = image_textures.get(&key) {
                    painter.image(
                        tex.id(),
                        sr,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    painter.rect_filled(sr, CornerRadius::same(2), Color32::from_gray(220));
                }
            }
            AnnotationItem::QrStamp {
                rect,
                side,
                modules,
                ..
            } => {
                let sr = map_normalized_rect(*rect, rotation_steps, page_rect);
                painter.rect_filled(sr, CornerRadius::same(2), Color32::WHITE);
                if *side > 0 && modules.len() == side * side {
                    let pad = sr.width().min(sr.height()) * 0.06;
                    let inner = sr.shrink(pad);
                    let cell_w = inner.width() / *side as f32;
                    let cell_h = inner.height() / *side as f32;
                    for row in 0..*side {
                        for col in 0..*side {
                            if modules[row * *side + col] {
                                let mr = Rect::from_min_size(
                                    Pos2::new(
                                        inner.min.x + col as f32 * cell_w,
                                        inner.min.y + row as f32 * cell_h,
                                    ),
                                    Vec2::new(cell_w + 0.35, cell_h + 0.35),
                                );
                                painter.rect_filled(mr, CornerRadius::ZERO, Color32::BLACK);
                            }
                        }
                    }
                }
                painter.rect_stroke(
                    sr,
                    CornerRadius::same(2),
                    Stroke::new(1.0, Color32::from_gray(180)),
                    egui::StrokeKind::Inside,
                );
            }
            AnnotationItem::StudyTape {
                rect,
                color,
                revealed,
                style,
                ..
            } => {
                let sr = map_normalized_rect(*rect, rotation_steps, page_rect);
                draw_study_tape(painter, sr, *color, *revealed, *style);
            }
            AnnotationItem::VoiceNote {
                pos,
                duration_secs,
                audio_path,
                color,
                ..
            } => {
                let p = map_normalized_point(*pos, rotation_steps, page_rect);
                let is_playing = playing_vn == Some(audio_path.as_path());
                let vr = Rect::from_center_size(p, Vec2::new(56.0, 22.0));
                let fill = if is_playing {
                    Color32::from_rgb(22, 163, 74)
                } else {
                    Color32::from_rgb(color[0], color[1], color[2])
                };
                painter.rect_filled(vr, CornerRadius::same(11), fill);
                painter.rect_stroke(
                    vr,
                    CornerRadius::same(11),
                    Stroke::new(1.5, Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
                let mins = (*duration_secs / 60.0).floor() as u32;
                let secs = (*duration_secs % 60.0).floor() as u32;
                let tag = if is_playing {
                    "STOP".to_string()
                } else {
                    format!("> {mins}:{secs:02}")
                };
                painter.text(
                    vr.center(),
                    egui::Align2::CENTER_CENTER,
                    tag,
                    FontId::proportional(10.5),
                    Color32::WHITE,
                );
            }
            AnnotationItem::Redaction { rect, .. } => {
                let sr = map_normalized_rect(*rect, rotation_steps, page_rect);
                painter.rect_filled(sr, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(0, 0, 0, 210));
                painter.rect_stroke(
                    sr,
                    CornerRadius::ZERO,
                    Stroke::new(1.8, Color32::from_rgb(239, 68, 68)),
                    egui::StrokeKind::Outside,
                );
                painter.text(
                    sr.center(),
                    egui::Align2::CENTER_CENTER,
                    "REDACT",
                    FontId::proportional((sr.height() * 0.45).clamp(8.0, 14.0)),
                    Color32::from_rgb(248, 113, 113),
                );
            }
        }

        // Draw crisp selection outline + bottom-right resize handle if selected
        if selected_idx == Some(ann_idx) {
            if let Some(br) = ann.bounding_rect() {
                let sr = map_normalized_rect(br, rotation_steps, page_rect).expand(3.0);
                painter.rect_stroke(
                    sr,
                    CornerRadius::same(2),
                    Stroke::new(1.8, accent),
                    egui::StrokeKind::Outside,
                );
                if ann.is_resizable() {
                    let handle_pos = map_normalized_point([br[2], br[3]], rotation_steps, page_rect);
                    let hr = Rect::from_center_size(handle_pos, Vec2::new(10.0, 10.0));
                    painter.rect_filled(hr, CornerRadius::same(2), Color32::WHITE);
                    painter.rect_stroke(
                        hr,
                        CornerRadius::same(2),
                        Stroke::new(1.8, accent),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
    }
}

fn hit_test_annotation(
    annotations: &[AnnotationItem],
    page_index: usize,
    norm: [f32; 2],
) -> Option<usize> {
    // Topmost annotation wins (reverse order)
    for (idx, ann) in annotations.iter().enumerate().rev() {
        if ann.page_index() != page_index {
            continue;
        }
        if let Some(r) = ann.bounding_rect() {
            let pad = 0.012;
            if norm[0] >= r[0] - pad
                && norm[0] <= r[2] + pad
                && norm[1] >= r[1] - pad
                && norm[1] <= r[3] + pad
            {
                return Some(idx);
            }
        }
    }
    None
}

fn page_resp_hover_pos_pre(ui: &egui::Ui, page_rect: Rect, rotation_steps: u8) -> Option<[f32; 2]> {
    let pos = ui.ctx().pointer_hover_pos()?;
    if !page_rect.contains(pos) {
        return None;
    }
    Some(screen_to_unrotated_norm(pos, page_rect, rotation_steps))
}

fn default_stamp_rect(center: [f32; 2], kind: &StampKind) -> [f32; 4] {
    let (w, h) = match kind {
        StampKind::Checkmark { .. } | StampKind::Cross { .. } => (0.045, 0.035),
        StampKind::SignatureDrawn { .. } | StampKind::SignatureTyped { .. } => (0.24, 0.08),
        StampKind::TextBadge { .. } => (0.22, 0.055),
    };
    let x0 = (center[0] - w * 0.5).clamp(0.01, 0.99 - w);
    let y0 = (center[1] - h * 0.5).clamp(0.01, 0.99 - h);
    [x0, y0, x0 + w, y0 + h]
}

fn find_link_at(data: &PageInteractiveData, norm: [f32; 2]) -> Option<&PageLink> {
    data.links.iter().find(|l| {
        norm[0] >= l.rect[0]
            && norm[0] <= l.rect[2]
            && norm[1] >= l.rect[1]
            && norm[1] <= l.rect[3]
    })
}

fn find_nearest_char(data: &PageInteractiveData, norm: [f32; 2], max_dist: f32) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (idx, c) in data.chars.iter().enumerate() {
        let cx = (c.rect[0] + c.rect[2]) * 0.5;
        let cy = (c.rect[1] + c.rect[3]) * 0.5;
        let d = (cx - norm[0]).hypot(cy - norm[1]);
        if d <= max_dist && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((idx, d));
        }
    }
    best.map(|(i, _)| i)
}

fn screen_to_unrotated_norm(pos: Pos2, page_rect: Rect, rotation_steps: u8) -> [f32; 2] {
    let sx = ((pos.x - page_rect.min.x) / page_rect.width().max(1.0)).clamp(0.0, 1.0);
    let sy = ((pos.y - page_rect.min.y) / page_rect.height().max(1.0)).clamp(0.0, 1.0);
    match rotation_steps % 4 {
        1 => [sy, 1.0 - sx],
        2 => [1.0 - sx, 1.0 - sy],
        3 => [1.0 - sy, sx],
        _ => [sx, sy],
    }
}

fn map_normalized_point(pt: [f32; 2], rotation_steps: u8, page_rect: Rect) -> Pos2 {
    let (rx, ry) = match rotation_steps % 4 {
        1 => (1.0 - pt[1], pt[0]),
        2 => (1.0 - pt[0], 1.0 - pt[1]),
        3 => (pt[1], 1.0 - pt[0]),
        _ => (pt[0], pt[1]),
    };
    Pos2::new(
        page_rect.min.x + rx * page_rect.width(),
        page_rect.min.y + ry * page_rect.height(),
    )
}

fn map_normalized_rect(r: [f32; 4], rotation_steps: u8, page_rect: Rect) -> Rect {
    let [x0, y0, x1, y1] = r;
    let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for c in corners {
        let p = map_normalized_point(c, rotation_steps, page_rect);
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    Rect::from_min_max(Pos2::new(min_x, min_y), Pos2::new(max_x, max_y))
}

fn autoscroll_velocity(delta_px: f32) -> f32 {
    let deadzone = 10.0f32;
    let abs = delta_px.abs();
    if abs <= deadzone {
        return 0.0;
    }
    let eff = abs - deadzone;
    let speed = (eff * 4.5 + eff * eff * 0.045).min(3800.0);
    speed * delta_px.signum()
}

fn paper_placeholder_color(theme: PaperTheme) -> Color32 {
    match theme {
        PaperTheme::Day => Color32::WHITE,
        PaperTheme::Sepia => Color32::from_rgb(246, 234, 204),
        PaperTheme::EyeCare => Color32::from_rgb(214, 238, 216),
        PaperTheme::SmartNight => Color32::from_rgb(24, 26, 32),
        PaperTheme::Night => Color32::from_rgb(26, 28, 34),
        PaperTheme::Amoled => Color32::from_rgb(8, 9, 12),
        PaperTheme::AmberNight => Color32::from_rgb(13, 17, 23),
    }
}

fn studio_menu_btn(
    ui: &mut egui::Ui,
    label: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let resp = ui.menu_button(RichText::new(format!("{label}   ")).size(12.0), add_contents);
    let r = resp.response.rect;
    let chev_rect = Rect::from_center_size(
        Pos2::new(r.max.x - 10.0, r.center().y + 0.5),
        Vec2::splat(10.5),
    );
    let col = if resp.response.hovered() || resp.inner.is_some() {
        ui.visuals().text_color()
    } else {
        icons::lerp_color(
            ui.visuals().text_color(),
            ui.visuals().weak_text_color(),
            0.35,
        )
    };
    icons::paint_icon(ui.painter(), chev_rect, Icon::ChevronDown, col);
    if resp.response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
}

fn studio_pill_btn(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    let text = if active {
        RichText::new(label).size(11.6).strong().color(Color32::WHITE)
    } else {
        RichText::new(label).size(11.6)
    };
    let mut btn = egui::Button::new(text)
        .corner_radius(CornerRadius::same(7))
        .min_size(Vec2::new(0.0, 25.0));
    btn = if active {
        btn.fill(ui.visuals().selection.bg_fill)
    } else {
        btn.fill(Color32::TRANSPARENT)
    };
    let resp = ui.add(btn);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

fn studio_icon_btn(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).size(12.0).strong())
        .corner_radius(CornerRadius::same(6))
        .min_size(Vec2::new(24.0, 24.0))
}

fn toolbar_btn(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    let text = if active {
        RichText::new(label).size(12.0).strong().color(Color32::WHITE)
    } else {
        RichText::new(label).size(12.0)
    };
    let mut btn = egui::Button::new(text)
        .corner_radius(CornerRadius::same(6))
        .min_size(Vec2::new(0.0, 28.0));
    if active {
        btn = btn
            .fill(ui.visuals().selection.bg_fill)
            .stroke(Stroke::new(1.0, ui.visuals().hyperlink_color));
    }
    ui.add(btn)
}

fn toolbar_icon_btn(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).size(12.5).strong())
        .corner_radius(CornerRadius::same(6))
        .min_size(Vec2::new(26.0, 28.0))
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn truncate_middle(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars || max_chars < 5 {
        return s.to_string();
    }
    let head = (max_chars - 1) / 2;
    let tail = max_chars - 1 - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(chars[chars.len() - tail..].iter());
    out
}

fn current_date_string() -> String {
    // Simple UTC/local-compatible YYYY-MM-DD from SystemTime without adding chrono crate
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    // Civil date from days since 1970-01-01 (Howard Hinnant algorithm)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}
