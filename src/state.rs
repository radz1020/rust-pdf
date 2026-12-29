use crate::student::{ColorLegend, Flashcard, StudyScratchpad};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentFile {
    pub path: PathBuf,
    pub last_page: usize,
    pub page_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserBookmark {
    pub page_index: usize,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SavedSignatureKind {
    Drawn(Vec<Vec<[f32; 2]>>),
    Typed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedSignature {
    pub name: String,
    pub kind: SavedSignatureKind,
    pub color: [u8; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    RustForge,
    #[serde(alias = "Dark")]
    Midnight,
    Light,
    Nord,
    Dracula,
    Catppuccin,
    Solarized,
    Parchment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamedWorkspace {
    pub name: String,
    pub files: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TranslateProvider {
    #[default]
    SmartFree,
    Gemini,
    OpenAiCompat,
    Ollama,
}

impl TranslateProvider {
    pub fn label(self) -> &'static str {
        match self {
            TranslateProvider::SmartFree => "Smart Free (Auto-Reflow)",
            TranslateProvider::Gemini => "Gemini AI (Best Arabic / Free Key)",
            TranslateProvider::OpenAiCompat => "OpenAI / Groq / DeepSeek API",
            TranslateProvider::Ollama => "Local Ollama AI (Offline)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TranslateStyle {
    #[default]
    Academic,
    Natural,
    Explain,
}

impl TranslateStyle {
    pub fn label(self) -> &'static str {
        match self {
            TranslateStyle::Academic => "Academic / Medical (keeps EN terms)",
            TranslateStyle::Natural => "Natural / Fluent (non-literal)",
            TranslateStyle::Explain => "Simple Study Explanation",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TranslatorConfig {
    pub target_lang: String,
    pub provider: TranslateProvider,
    pub style: TranslateStyle,
    pub gemini_api_key: String,
    pub gemini_model: String,
    pub openai_host: String,
    pub openai_path: String,
    pub openai_api_key: String,
    pub openai_model: String,
    pub use_ollama: bool,
    pub ollama_host: String,
    pub ollama_port: u16,
    pub ollama_model: String,
}

impl Default for TranslatorConfig {
    fn default() -> Self {
        Self {
            target_lang: "ar".to_string(),
            provider: TranslateProvider::SmartFree,
            style: TranslateStyle::Academic,
            gemini_api_key: String::new(),
            gemini_model: "gemini-2.5-flash".to_string(),
            openai_host: "api.groq.com".to_string(),
            openai_path: "/openai/v1/chat/completions".to_string(),
            openai_api_key: String::new(),
            openai_model: "llama-3.3-70b-versatile".to_string(),
            use_ollama: false,
            ollama_host: "127.0.0.1".to_string(),
            ollama_port: 11434,
            ollama_model: "llama3.2".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaperTheme {
    Day,
    Sepia,
    EyeCare,
    Night,
    SmartNight,
    Amoled,
    AmberNight,
}

impl PaperTheme {
    pub const ALL: &'static [PaperTheme] = &[
        PaperTheme::Day,
        PaperTheme::Sepia,
        PaperTheme::EyeCare,
        PaperTheme::SmartNight,
        PaperTheme::Night,
        PaperTheme::Amoled,
        PaperTheme::AmberNight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PaperTheme::Day => "Day",
            PaperTheme::Sepia => "Sepia",
            PaperTheme::EyeCare => "Eye Care",
            PaperTheme::SmartNight => "Smart Night",
            PaperTheme::Night => "Night",
            PaperTheme::Amoled => "AMOLED",
            PaperTheme::AmberNight => "Amber",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewMode {
    Continuous,
    SinglePage,
    BookSpread,
    BookSpreadCover,
}

impl ViewMode {
    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Continuous => "Scroll",
            ViewMode::SinglePage => "Single",
            ViewMode::BookSpread => "2-Page",
            ViewMode::BookSpreadCover => "Book",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZoomMode {
    FitWidth,
    FitPage,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: ThemeMode,
    pub paper_theme: PaperTheme,
    pub view_mode: ViewMode,
    pub show_sidebar: bool,
    pub restore_session: bool,
    pub auto_reload: bool,
    pub last_open_files: Vec<PathBuf>,
    pub recent_files: Vec<RecentFile>,
    pub bookmarks: HashMap<String, Vec<UserBookmark>>,
    pub signatures: Vec<SavedSignature>,
    pub workspaces: Vec<NamedWorkspace>,
    pub translator: TranslatorConfig,
    pub color_legend: ColorLegend,
    pub flashcards: Vec<Flashcard>,
    pub scratchpads: HashMap<String, StudyScratchpad>,
    pub study_minutes_today: u32,
    pub pages_read_today: u32,
    pub last_study_date: String,
    pub default_voice_id: String,
    pub source_voice_id: String,
    pub translated_voice_id: String,
    pub update_github_repo: String,
    pub update_auto_check: bool,
    pub update_include_prereleases: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::RustForge,
            paper_theme: PaperTheme::Day,
            view_mode: ViewMode::Continuous,
            show_sidebar: true,
            restore_session: true,
            auto_reload: true,
            last_open_files: Vec::new(),
            recent_files: Vec::new(),
            bookmarks: HashMap::new(),
            signatures: Vec::new(),
            workspaces: Vec::new(),
            translator: TranslatorConfig::default(),
            color_legend: ColorLegend::default(),
            flashcards: Vec::new(),
            scratchpads: HashMap::new(),
            study_minutes_today: 0,
            pages_read_today: 0,
            last_study_date: String::new(),
            default_voice_id: "liam".to_string(),
            source_voice_id: "liam".to_string(),
            translated_voice_id: "salman".to_string(),
            update_github_repo: String::new(),
            update_auto_check: true,
            update_include_prereleases: false,
        }
    }
}

impl AppConfig {
    fn config_path() -> Option<PathBuf> {
        directories::ProjectDirs::from("app", "RustPDF", "Rust PDF")
            .map(|d| d.config_dir().join("config.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn record_recent(&mut self, path: &Path, last_page: usize, page_count: usize) {
        self.recent_files.retain(|r| r.path != path);
        self.recent_files.insert(
            0,
            RecentFile {
                path: path.to_path_buf(),
                last_page,
                page_count,
            },
        );
        self.recent_files.truncate(16);
        self.save();
    }

    pub fn last_page_for(&self, path: &Path) -> usize {
        self.recent_files
            .iter()
            .find(|r| r.path == path)
            .map(|r| r.last_page)
            .unwrap_or(0)
    }

    pub fn bookmarks_for(&self, path: &Path) -> Vec<UserBookmark> {
        self.bookmarks
            .get(&path.to_string_lossy().to_string())
            .cloned()
            .unwrap_or_default()
    }

    pub fn add_bookmark(&mut self, path: &Path, page_index: usize, label: String) {
        let key = path.to_string_lossy().to_string();
        let list = self.bookmarks.entry(key).or_default();
        if let Some(existing) = list.iter_mut().find(|b| b.page_index == page_index) {
            existing.label = label;
        } else {
            list.push(UserBookmark { page_index, label });
            list.sort_by_key(|b| b.page_index);
        }
        self.save();
    }

    pub fn remove_bookmark(&mut self, path: &Path, page_index: usize) {
        let key = path.to_string_lossy().to_string();
        if let Some(list) = self.bookmarks.get_mut(&key) {
            list.retain(|b| b.page_index != page_index);
        }
        self.save();
    }
}
