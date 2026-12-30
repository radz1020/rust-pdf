use crate::state::ThemeMode;
use egui::{Color32, Stroke, Visuals};

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub tab_bar: Color32,
    pub ribbon_strip: Color32,
    pub ribbon_bar: Color32,
    pub search_bar: Color32,
    pub sidebar: Color32,
    pub status_bar: Color32,
    pub canvas_bg: Color32,
    pub card_bg: Color32,
    pub card_row_bg: Color32,
    pub border: Color32,
    pub window_fill: Color32,
    pub widget_fill: Color32,
    pub text_color: Color32,
}

impl ThemeMode {
    pub const ALL: &'static [ThemeMode] = &[
        ThemeMode::RustForge,
        ThemeMode::Midnight,
        ThemeMode::Light,
        ThemeMode::Nord,
        ThemeMode::Dracula,
        ThemeMode::Catppuccin,
        ThemeMode::Solarized,
        ThemeMode::Parchment,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::RustForge => "Rust Forge",
            ThemeMode::Midnight => "Midnight",
            ThemeMode::Light => "Crisp Light",
            ThemeMode::Nord => "Nord Frost",
            ThemeMode::Dracula => "Dracula",
            ThemeMode::Catppuccin => "Catppuccin",
            ThemeMode::Solarized => "Solarized",
            ThemeMode::Parchment => "Parchment",
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            ThemeMode::RustForge => ThemePalette {
                is_dark: true,
                accent: Color32::from_rgb(234, 88, 12),      // Iconic Rust orange
                accent_soft: Color32::from_rgb(251, 146, 60),
                tab_bar: Color32::from_rgb(20, 18, 20),
                ribbon_strip: Color32::from_rgb(28, 25, 28),
                ribbon_bar: Color32::from_rgb(35, 31, 35),
                search_bar: Color32::from_rgb(41, 36, 40),
                sidebar: Color32::from_rgb(25, 22, 25),
                status_bar: Color32::from_rgb(20, 18, 20),
                canvas_bg: Color32::from_rgb(17, 15, 17),
                card_bg: Color32::from_rgb(31, 27, 30),
                card_row_bg: Color32::from_rgb(40, 35, 39),
                border: Color32::from_rgb(58, 50, 54),
                window_fill: Color32::from_rgb(30, 26, 29),
                widget_fill: Color32::from_rgb(45, 39, 43),
                text_color: Color32::from_rgb(244, 240, 236),
            },
            ThemeMode::Midnight => ThemePalette {
                is_dark: true,
                accent: Color32::from_rgb(225, 29, 72),
                accent_soft: Color32::from_rgb(244, 63, 94),
                tab_bar: Color32::from_rgb(18, 20, 25),
                ribbon_strip: Color32::from_rgb(25, 28, 35),
                ribbon_bar: Color32::from_rgb(31, 34, 42),
                search_bar: Color32::from_rgb(36, 40, 49),
                sidebar: Color32::from_rgb(23, 25, 32),
                status_bar: Color32::from_rgb(18, 20, 25),
                canvas_bg: Color32::from_rgb(15, 17, 22),
                card_bg: Color32::from_rgb(28, 31, 38),
                card_row_bg: Color32::from_rgb(35, 39, 48),
                border: Color32::from_rgb(48, 52, 64),
                window_fill: Color32::from_rgb(28, 31, 38),
                widget_fill: Color32::from_rgb(42, 46, 57),
                text_color: Color32::from_rgb(236, 240, 248),
            },
            ThemeMode::Light => ThemePalette {
                is_dark: false,
                accent: Color32::from_rgb(234, 88, 12),
                accent_soft: Color32::from_rgb(194, 65, 12),
                tab_bar: Color32::from_rgb(229, 232, 239),
                ribbon_strip: Color32::from_rgb(240, 242, 247),
                ribbon_bar: Color32::from_rgb(249, 250, 252),
                search_bar: Color32::from_rgb(242, 244, 249),
                sidebar: Color32::from_rgb(241, 243, 248),
                status_bar: Color32::from_rgb(233, 236, 242),
                canvas_bg: Color32::from_rgb(220, 224, 232),
                card_bg: Color32::WHITE,
                card_row_bg: Color32::from_rgb(244, 246, 250),
                border: Color32::from_rgb(214, 219, 229),
                window_fill: Color32::from_rgb(250, 251, 253),
                widget_fill: Color32::from_rgb(235, 238, 245),
                text_color: Color32::from_rgb(24, 28, 36),
            },
            ThemeMode::Nord => ThemePalette {
                is_dark: true,
                accent: Color32::from_rgb(94, 129, 172),     // Nord Frost Blue
                accent_soft: Color32::from_rgb(136, 192, 208),
                tab_bar: Color32::from_rgb(36, 41, 51),
                ribbon_strip: Color32::from_rgb(46, 52, 64),
                ribbon_bar: Color32::from_rgb(53, 60, 74),
                search_bar: Color32::from_rgb(59, 66, 82),
                sidebar: Color32::from_rgb(42, 48, 60),
                status_bar: Color32::from_rgb(36, 41, 51),
                canvas_bg: Color32::from_rgb(31, 36, 45),
                card_bg: Color32::from_rgb(46, 52, 64),
                card_row_bg: Color32::from_rgb(59, 66, 82),
                border: Color32::from_rgb(76, 86, 106),
                window_fill: Color32::from_rgb(46, 52, 64),
                widget_fill: Color32::from_rgb(67, 76, 94),
                text_color: Color32::from_rgb(236, 239, 244),
            },
            ThemeMode::Dracula => ThemePalette {
                is_dark: true,
                accent: Color32::from_rgb(155, 107, 255),    // Dracula Purple
                accent_soft: Color32::from_rgb(189, 147, 249),
                tab_bar: Color32::from_rgb(30, 31, 41),
                ribbon_strip: Color32::from_rgb(40, 42, 54),
                ribbon_bar: Color32::from_rgb(48, 51, 66),
                search_bar: Color32::from_rgb(54, 58, 76),
                sidebar: Color32::from_rgb(34, 36, 47),
                status_bar: Color32::from_rgb(30, 31, 41),
                canvas_bg: Color32::from_rgb(25, 26, 35),
                card_bg: Color32::from_rgb(40, 42, 54),
                card_row_bg: Color32::from_rgb(54, 58, 76),
                border: Color32::from_rgb(68, 71, 90),
                window_fill: Color32::from_rgb(40, 42, 54),
                widget_fill: Color32::from_rgb(60, 63, 82),
                text_color: Color32::from_rgb(248, 248, 242),
            },
            ThemeMode::Catppuccin => ThemePalette {
                is_dark: true,
                accent: Color32::from_rgb(180, 128, 245),    // Catppuccin Mauve
                accent_soft: Color32::from_rgb(245, 194, 231),
                tab_bar: Color32::from_rgb(17, 17, 27),
                ribbon_strip: Color32::from_rgb(24, 24, 37),
                ribbon_bar: Color32::from_rgb(30, 30, 46),
                search_bar: Color32::from_rgb(37, 37, 56),
                sidebar: Color32::from_rgb(24, 24, 37),
                status_bar: Color32::from_rgb(17, 17, 27),
                canvas_bg: Color32::from_rgb(17, 17, 27),
                card_bg: Color32::from_rgb(30, 30, 46),
                card_row_bg: Color32::from_rgb(42, 43, 61),
                border: Color32::from_rgb(69, 71, 90),
                window_fill: Color32::from_rgb(30, 30, 46),
                widget_fill: Color32::from_rgb(49, 50, 68),
                text_color: Color32::from_rgb(205, 214, 244),
            },
            ThemeMode::Solarized => ThemePalette {
                is_dark: true,
                accent: Color32::from_rgb(42, 161, 152),     // Solarized Cyan
                accent_soft: Color32::from_rgb(38, 139, 210),
                tab_bar: Color32::from_rgb(0, 33, 42),
                ribbon_strip: Color32::from_rgb(0, 43, 54),
                ribbon_bar: Color32::from_rgb(7, 54, 66),
                search_bar: Color32::from_rgb(10, 64, 78),
                sidebar: Color32::from_rgb(0, 39, 49),
                status_bar: Color32::from_rgb(0, 33, 42),
                canvas_bg: Color32::from_rgb(0, 29, 37),
                card_bg: Color32::from_rgb(7, 54, 66),
                card_row_bg: Color32::from_rgb(12, 66, 80),
                border: Color32::from_rgb(36, 84, 96),
                window_fill: Color32::from_rgb(7, 54, 66),
                widget_fill: Color32::from_rgb(16, 74, 88),
                text_color: Color32::from_rgb(238, 232, 213),
            },
            ThemeMode::Parchment => ThemePalette {
                is_dark: false,
                accent: Color32::from_rgb(180, 83, 9),       // Warm Terracotta
                accent_soft: Color32::from_rgb(194, 65, 12),
                tab_bar: Color32::from_rgb(228, 218, 200),
                ribbon_strip: Color32::from_rgb(238, 230, 215),
                ribbon_bar: Color32::from_rgb(246, 240, 229),
                search_bar: Color32::from_rgb(240, 233, 219),
                sidebar: Color32::from_rgb(239, 232, 218),
                status_bar: Color32::from_rgb(229, 220, 203),
                canvas_bg: Color32::from_rgb(218, 208, 190),
                card_bg: Color32::from_rgb(252, 248, 240),
                card_row_bg: Color32::from_rgb(242, 235, 222),
                border: Color32::from_rgb(206, 193, 171),
                window_fill: Color32::from_rgb(248, 243, 233),
                widget_fill: Color32::from_rgb(233, 224, 207),
                text_color: Color32::from_rgb(48, 36, 26),
            },
        }
    }
}

pub fn install_system_unicode_fonts(ctx: &egui::Context) {
    #[cfg(windows)]
    {
        let candidates = [
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\tahoma.ttf",
            r"C:\Windows\Fonts\arial.ttf",
        ];
        for path in candidates {
            if let Ok(bytes) = std::fs::read(path) {
                let mut fonts = egui::FontDefinitions::default();
                fonts.font_data.insert(
                    "win_unicode".to_owned(),
                    std::sync::Arc::new(egui::FontData::from_owned(bytes)),
                );
                if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                    fam.push("win_unicode".to_owned());
                }
                if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                    fam.push("win_unicode".to_owned());
                }
                ctx.set_fonts(fonts);
                break;
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = ctx;
    }
}

pub fn current_palette(ctx: &egui::Context) -> ThemePalette {
    ctx.data(|d| {
        d.get_temp::<ThemePalette>(egui::Id::unique("rustpdf_active_palette"))
            .unwrap_or_else(|| ThemeMode::RustForge.palette())
    })
}

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let p = mode.palette();
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::unique("rustpdf_active_palette"), p);
    });
    let mut visuals = if p.is_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.window_fill = p.window_fill;
    visuals.extreme_bg_color = if p.is_dark {
        p.tab_bar
    } else {
        Color32::from_rgb(241, 244, 249)
    };
    visuals.faint_bg_color = p.card_row_bg;
    visuals.window_corner_radius = egui::CornerRadius::same(12);
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_shadow = egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if p.is_dark { 120 } else { 36 }),
    };
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if p.is_dark { 110 } else { 30 }),
    };
    visuals.panel_fill = p.ribbon_bar;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border.gamma_multiply(0.85));
    visuals.widgets.inactive.weak_bg_fill = p.widget_fill;
    visuals.widgets.inactive.bg_fill = p.widget_fill;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border.gamma_multiply(0.6));
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(7);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(7);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent_soft);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(7);
    visuals.widgets.open.corner_radius = egui::CornerRadius::same(7);
    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.hyperlink_color = p.accent_soft;
    visuals.override_text_color = Some(p.text_color);
    ctx.set_visuals(visuals);

    // Polished modern spacing across menus, buttons, and inputs
    let egui_theme = if p.is_dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.style_mut_of(egui_theme, |style| {
        style.spacing.button_padding = egui::Vec2::new(9.0, 4.5);
        style.spacing.menu_margin = egui::Margin::same(8);
        style.spacing.menu_spacing = 4.0;
        style.spacing.item_spacing = egui::Vec2::new(7.0, 5.0);
        style.spacing.combo_height = 280.0;
    });
}
