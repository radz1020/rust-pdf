use egui::{Color32, CornerRadius, CursorIcon, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

/// Crisp Lucide-style 2D vector icons painted directly on GPU (sharp at any DPI, zero emoji/font gaps).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Pages,
    Outline,
    Notes,
    Bookmark,
    Search,
    FolderSearch,
    FolderOpen,
    FilePlus,
    Save,
    Updates,
    Command,
    Pen,
    Study,
    Present,
    Translate,
    Volume,
    Mic,
    Copy,
    Card,
    Layers,
    Sparkle,
    Document,
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    Minus,
    Plus,
    Clock,
    Flip,
    Close,
    Check,
}

/// Smooth color interpolation for 150-220ms hover and state transitions.
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 * inv + b.r() as f32 * t).round() as u8,
        (a.g() as f32 * inv + b.g() as f32 * t).round() as u8,
        (a.b() as f32 * inv + b.b() as f32 * t).round() as u8,
        (a.a() as f32 * inv + b.a() as f32 * t).round() as u8,
    )
}

/// Paints a crisp vector icon inside `rect` with consistent stroke weight.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let u = s / 16.0;
    let stroke = Stroke::new((1.45 * u).clamp(1.2, 2.2), color);
    let thin = Stroke::new((1.2 * u).clamp(1.0, 1.8), color);

    let pt = |x: f32, y: f32| Pos2::new(c.x + (x - 8.0) * u, c.y + (y - 8.0) * u);

    match icon {
        Icon::Pages => {
            let r1 = Rect::from_min_max(pt(2.5, 2.5), pt(7.0, 7.0));
            let r2 = Rect::from_min_max(pt(9.0, 2.5), pt(13.5, 7.0));
            let r3 = Rect::from_min_max(pt(2.5, 9.0), pt(7.0, 13.5));
            let r4 = Rect::from_min_max(pt(9.0, 9.0), pt(13.5, 13.5));
            for r in [r1, r2, r3, r4] {
                painter.rect_stroke(r, CornerRadius::same(2), thin, StrokeKind::Middle);
            }
        }
        Icon::Outline => {
            for (y, x0) in [(4.0, 5.0), (8.0, 5.0), (12.0, 5.0)] {
                painter.circle_filled(pt(2.8, y), 1.0 * u, color);
                painter.line_segment([pt(x0, y), pt(13.5, y)], stroke);
            }
        }
        Icon::Notes => {
            let r = Rect::from_min_max(pt(3.0, 2.2), pt(13.0, 13.8));
            painter.rect_stroke(r, CornerRadius::same(2), thin, StrokeKind::Middle);
            painter.line_segment([pt(5.5, 5.8), pt(10.5, 5.8)], thin);
            painter.line_segment([pt(5.5, 8.6), pt(10.5, 8.6)], thin);
            painter.line_segment([pt(5.5, 11.2), pt(8.8, 11.2)], thin);
        }
        Icon::Bookmark => {
            let pts = vec![
                pt(4.0, 2.5),
                pt(12.0, 2.5),
                pt(12.0, 13.8),
                pt(8.0, 10.8),
                pt(4.0, 13.8),
                pt(4.0, 2.5),
            ];
            painter.add(egui::Shape::line(pts, stroke));
        }
        Icon::Search => {
            painter.circle_stroke(pt(7.0, 7.0), 4.1 * u, stroke);
            painter.line_segment([pt(10.1, 10.1), pt(13.6, 13.6)], stroke);
        }
        Icon::FolderSearch => {
            let pts = vec![
                pt(2.2, 4.0),
                pt(6.2, 4.0),
                pt(7.6, 5.5),
                pt(13.8, 5.5),
                pt(13.8, 12.8),
                pt(2.2, 12.8),
                pt(2.2, 4.0),
            ];
            painter.add(egui::Shape::line(pts, thin));
            painter.circle_stroke(pt(8.0, 9.0), 2.1 * u, thin);
            painter.line_segment([pt(9.6, 10.6), pt(11.4, 12.1)], thin);
        }
        Icon::FolderOpen => {
            let pts = vec![
                pt(2.0, 4.2),
                pt(6.0, 4.2),
                pt(7.5, 5.8),
                pt(13.8, 5.8),
                pt(13.8, 12.8),
                pt(2.0, 12.8),
                pt(2.0, 4.2),
            ];
            painter.add(egui::Shape::line(pts, stroke));
            painter.line_segment([pt(2.4, 8.2), pt(13.4, 8.2)], thin);
        }
        Icon::FilePlus => {
            let pts = vec![
                pt(3.5, 2.2),
                pt(9.8, 2.2),
                pt(12.8, 5.2),
                pt(12.8, 13.8),
                pt(3.5, 13.8),
                pt(3.5, 2.2),
            ];
            painter.add(egui::Shape::line(pts, thin));
            painter.line_segment([pt(8.0, 7.0), pt(8.0, 11.4)], stroke);
            painter.line_segment([pt(5.8, 9.2), pt(10.2, 9.2)], stroke);
        }
        Icon::Save => {
            let r = Rect::from_min_max(pt(2.8, 2.5), pt(13.2, 13.5));
            painter.rect_stroke(r, CornerRadius::same(2), thin, StrokeKind::Middle);
            let top = Rect::from_min_max(pt(5.0, 2.5), pt(10.5, 6.2));
            painter.rect_stroke(top, CornerRadius::ZERO, thin, StrokeKind::Middle);
            let bot = Rect::from_min_max(pt(5.0, 9.2), pt(11.0, 13.5));
            painter.rect_stroke(bot, CornerRadius::ZERO, thin, StrokeKind::Middle);
        }
        Icon::Updates => {
            // Circular refresh arrow
            let r = 4.6 * u;
            let mut pts = Vec::with_capacity(14);
            for i in 0..=11 {
                let a = -0.35 + (i as f32 / 11.0) * std::f32::consts::PI * 1.65;
                pts.push(Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r));
            }
            painter.add(egui::Shape::line(pts, stroke));
            painter.line_segment([pt(10.6, 3.2), pt(12.8, 4.4)], stroke);
            painter.line_segment([pt(12.8, 4.4), pt(11.5, 6.6)], stroke);
        }
        Icon::Command => {
            // Clean terminal/palette chevron >_
            painter.line_segment([pt(3.2, 5.0), pt(6.8, 8.0)], stroke);
            painter.line_segment([pt(6.8, 8.0), pt(3.2, 11.0)], stroke);
            painter.line_segment([pt(8.2, 11.2), pt(13.0, 11.2)], stroke);
        }
        Icon::Pen => {
            painter.line_segment([pt(3.2, 12.8), pt(11.4, 4.6)], stroke);
            painter.line_segment([pt(9.6, 2.8), pt(13.2, 6.4)], thin);
            painter.line_segment([pt(3.2, 12.8), pt(5.8, 12.2)], thin);
            painter.line_segment([pt(3.2, 12.8), pt(3.8, 10.2)], thin);
        }
        Icon::Study => {
            // Open book
            painter.line_segment([pt(8.0, 4.2), pt(8.0, 12.8)], thin);
            let left = vec![pt(8.0, 4.4), pt(2.6, 3.5), pt(2.6, 12.0), pt(8.0, 12.8)];
            let right = vec![pt(8.0, 4.4), pt(13.4, 3.5), pt(13.4, 12.0), pt(8.0, 12.8)];
            painter.add(egui::Shape::line(left, thin));
            painter.add(egui::Shape::line(right, thin));
        }
        Icon::Present => {
            let pts = vec![pt(4.8, 3.2), pt(13.0, 8.0), pt(4.8, 12.8)];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Translate => {
            // Globe
            painter.circle_stroke(c, 5.2 * u, thin);
            painter.line_segment([pt(2.8, 8.0), pt(13.2, 8.0)], thin);
            painter.line_segment([pt(8.0, 2.8), pt(8.0, 13.2)], thin);
            painter.line_segment([pt(4.6, 4.8), pt(11.4, 4.8)], thin);
            painter.line_segment([pt(4.6, 11.2), pt(11.4, 11.2)], thin);
        }
        Icon::Volume => {
            let spk = vec![
                pt(2.6, 6.2),
                pt(5.2, 6.2),
                pt(8.4, 3.5),
                pt(8.4, 12.5),
                pt(5.2, 9.8),
                pt(2.6, 9.8),
                pt(2.6, 6.2),
            ];
            painter.add(egui::Shape::line(spk, thin));
            painter.line_segment([pt(10.6, 6.0), pt(11.4, 8.0)], thin);
            painter.line_segment([pt(11.4, 8.0), pt(10.6, 10.0)], thin);
            painter.line_segment([pt(12.4, 4.6), pt(13.4, 8.0)], thin);
            painter.line_segment([pt(13.4, 8.0), pt(12.4, 11.4)], thin);
        }
        Icon::Mic => {
            let body = Rect::from_min_max(pt(6.0, 2.4), pt(10.0, 8.8));
            painter.rect_stroke(body, CornerRadius::same(4), thin, StrokeKind::Middle);
            let arc = vec![pt(4.2, 7.6), pt(4.8, 10.4), pt(8.0, 11.4), pt(11.2, 10.4), pt(11.8, 7.6)];
            painter.add(egui::Shape::line(arc, thin));
            painter.line_segment([pt(8.0, 11.4), pt(8.0, 13.8)], thin);
            painter.line_segment([pt(5.8, 13.8), pt(10.2, 13.8)], thin);
        }
        Icon::Copy => {
            let front = Rect::from_min_max(pt(5.5, 5.5), pt(13.2, 13.2));
            painter.rect_stroke(front, CornerRadius::same(2), thin, StrokeKind::Middle);
            let back = vec![pt(5.5, 10.5), pt(2.8, 10.5), pt(2.8, 2.8), pt(10.5, 2.8), pt(10.5, 5.5)];
            painter.add(egui::Shape::line(back, thin));
        }
        Icon::Card => {
            let r = Rect::from_min_max(pt(2.4, 4.0), pt(13.6, 12.2));
            painter.rect_stroke(r, CornerRadius::same(2), thin, StrokeKind::Middle);
            painter.line_segment([pt(2.4, 7.2), pt(13.6, 7.2)], thin);
        }
        Icon::Layers => {
            let top = vec![pt(8.0, 2.6), pt(13.6, 5.6), pt(8.0, 8.6), pt(2.4, 5.6), pt(8.0, 2.6)];
            painter.add(egui::Shape::line(top, thin));
            let mid = vec![pt(2.4, 8.5), pt(8.0, 11.4), pt(13.6, 8.5)];
            painter.add(egui::Shape::line(mid, thin));
            let bot = vec![pt(2.4, 11.2), pt(8.0, 14.0), pt(13.6, 11.2)];
            painter.add(egui::Shape::line(bot, thin));
        }
        Icon::Sparkle => {
            let pts = vec![
                pt(8.0, 2.0),
                pt(9.6, 6.4),
                pt(14.0, 8.0),
                pt(9.6, 9.6),
                pt(8.0, 14.0),
                pt(6.4, 9.6),
                pt(2.0, 8.0),
                pt(6.4, 6.4),
                pt(8.0, 2.0),
            ];
            painter.add(egui::Shape::line(pts, thin));
        }
        Icon::Document => {
            let pts = vec![
                pt(3.4, 2.2),
                pt(9.6, 2.2),
                pt(12.6, 5.2),
                pt(12.6, 13.8),
                pt(3.4, 13.8),
                pt(3.4, 2.2),
            ];
            painter.add(egui::Shape::line(pts, thin));
            painter.line_segment([pt(9.6, 2.2), pt(9.6, 5.2)], thin);
            painter.line_segment([pt(9.6, 5.2), pt(12.6, 5.2)], thin);
            painter.line_segment([pt(5.4, 8.2), pt(10.6, 8.2)], thin);
            painter.line_segment([pt(5.4, 10.8), pt(9.2, 10.8)], thin);
        }
        Icon::ChevronLeft => {
            painter.line_segment([pt(10.0, 3.6), pt(5.6, 8.0)], stroke);
            painter.line_segment([pt(5.6, 8.0), pt(10.0, 12.4)], stroke);
        }
        Icon::ChevronRight => {
            painter.line_segment([pt(6.0, 3.6), pt(10.4, 8.0)], stroke);
            painter.line_segment([pt(10.4, 8.0), pt(6.0, 12.4)], stroke);
        }
        Icon::ChevronDown => {
            painter.line_segment([pt(4.0, 6.0), pt(8.0, 10.2)], stroke);
            painter.line_segment([pt(8.0, 10.2), pt(12.0, 6.0)], stroke);
        }
        Icon::Minus => {
            painter.line_segment([pt(4.0, 8.0), pt(12.0, 8.0)], stroke);
        }
        Icon::Plus => {
            painter.line_segment([pt(8.0, 4.0), pt(8.0, 12.0)], stroke);
            painter.line_segment([pt(4.0, 8.0), pt(12.0, 8.0)], stroke);
        }
        Icon::Clock => {
            painter.circle_stroke(c, 5.2 * u, thin);
            painter.line_segment([pt(8.0, 4.8), pt(8.0, 8.2)], stroke);
            painter.line_segment([pt(8.0, 8.2), pt(10.6, 9.6)], stroke);
        }
        Icon::Flip => {
            painter.line_segment([pt(3.0, 6.0), pt(13.0, 6.0)], stroke);
            painter.line_segment([pt(10.2, 3.6), pt(13.0, 6.0)], stroke);
            painter.line_segment([pt(10.2, 8.4), pt(13.0, 6.0)], stroke);
            painter.line_segment([pt(13.0, 10.6), pt(3.0, 10.6)], stroke);
            painter.line_segment([pt(5.8, 8.2), pt(3.0, 10.6)], stroke);
            painter.line_segment([pt(5.8, 13.0), pt(3.0, 10.6)], stroke);
        }
        Icon::Close => {
            painter.line_segment([pt(4.2, 4.2), pt(11.8, 11.8)], stroke);
            painter.line_segment([pt(11.8, 4.2), pt(4.2, 11.8)], stroke);
        }
        Icon::Check => {
            painter.line_segment([pt(3.2, 8.4), pt(6.5, 11.8)], stroke);
            painter.line_segment([pt(6.5, 11.8), pt(13.0, 4.6)], stroke);
        }
    }
}

/// Smoothly animated top-bar pill button with a crisp vector icon + hover micro-transition (180ms).
pub fn animated_icon_pill(
    ui: &mut Ui,
    id_salt: &str,
    icon: Icon,
    label: &str,
    active: bool,
    accent: Color32,
) -> Response {
    let font_id = egui::FontId::proportional(11.6);
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        font_id,
        ui.visuals().text_color(),
    );
    let icon_sz = 13.0;
    let gap = if label.is_empty() { 0.0 } else { 5.0 };
    let pad_x = 9.0;
    let w = pad_x * 2.0 + icon_sz + gap + galley.size().x;
    let h = 25.0;

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let hover_t = ui
        .ctx()
        .animate_bool_with_time(ui.scope_id().with(id_salt).with("hov"), resp.hovered(), 0.16);
    let active_t = ui
        .ctx()
        .animate_bool_with_time(ui.scope_id().with(id_salt).with("act"), active, 0.18);

    let idle_hover = if ui.visuals().dark_mode {
        Color32::from_white_alpha(18)
    } else {
        Color32::from_black_alpha(16)
    };
    let bg = lerp_color(
        lerp_color(Color32::TRANSPARENT, idle_hover, hover_t),
        accent,
        active_t,
    );
    let border = if active_t > 0.05 {
        Stroke::new(1.0, accent.gamma_multiply(0.95))
    } else if hover_t > 0.05 {
        Stroke::new(1.0, accent.gamma_multiply(0.42 * hover_t))
    } else {
        Stroke::NONE
    };

    let muted_fg = lerp_color(ui.visuals().text_color(), ui.visuals().weak_text_color(), 0.35);
    let fg = lerp_color(ui.visuals().text_color(), Color32::WHITE, active_t);
    let icon_col = lerp_color(
        lerp_color(muted_fg, accent, hover_t * 0.8),
        Color32::WHITE,
        active_t,
    );

    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect(rect, CornerRadius::same(7), bg, border, StrokeKind::Inside);
        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.min.x + pad_x + icon_sz * 0.5, rect.center().y),
            Vec2::splat(icon_sz),
        );
        paint_icon(ui.painter(), icon_rect, icon, icon_col);
        if !label.is_empty() {
            let text_pos = Pos2::new(
                icon_rect.max.x + gap,
                rect.center().y - galley.size().y * 0.5,
            );
            let text_galley = ui.painter().layout_no_wrap(
                label.to_string(),
                egui::FontId::proportional(11.6),
                fg,
            );
            ui.painter().galley(text_pos, text_galley, fg);
        }
    }
    resp
}

/// Smoothly animated Left Activity Rail icon button with glowing vertical indicator bar & 180ms transition.
pub fn animated_rail_btn(
    ui: &mut Ui,
    id_salt: &str,
    icon: Icon,
    label: &str,
    active: bool,
    accent: Color32,
) -> Response {
    let size = Vec2::new(46.0, 40.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let hover_t = ui
        .ctx()
        .animate_bool_with_time(ui.scope_id().with(id_salt).with("rhov"), resp.hovered(), 0.16);
    let active_t = ui
        .ctx()
        .animate_bool_with_time(ui.scope_id().with(id_salt).with("ract"), active, 0.20);

    let hover_bg = if ui.visuals().dark_mode {
        Color32::from_white_alpha(15)
    } else {
        Color32::from_black_alpha(14)
    };
    let active_bg = accent.gamma_multiply(0.22);
    let bg = lerp_color(lerp_color(Color32::TRANSPARENT, hover_bg, hover_t), active_bg, active_t);

    let muted_rail = lerp_color(ui.visuals().text_color(), ui.visuals().weak_text_color(), 0.38);
    let fg = lerp_color(
        lerp_color(muted_rail, ui.visuals().text_color(), hover_t),
        accent,
        active_t,
    );

    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, CornerRadius::same(8), bg);

        // Animated left edge active bar
        if active_t > 0.02 {
            let bar_h = 20.0 * active_t;
            let bar = Rect::from_center_size(
                Pos2::new(rect.min.x + 1.5, rect.center().y),
                Vec2::new(3.0, bar_h),
            );
            ui.painter().rect_filled(bar, CornerRadius::same(2), accent);
        }

        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.min.y + 14.5),
            Vec2::splat(15.0),
        );
        paint_icon(ui.painter(), icon_rect, icon, fg);

        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            egui::FontId::proportional(9.4),
            fg,
        );
        let tpos = Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.max.y - galley.size().y - 3.5,
        );
        ui.painter().galley(tpos, galley, fg);
    }

    resp
}

/// Primary elevated button with crisp vector icon + smooth hover glow.
pub fn animated_primary_btn(
    ui: &mut Ui,
    id_salt: &str,
    icon: Icon,
    label: &str,
    accent: Color32,
    min_size: Vec2,
) -> Response {
    let font_id = egui::FontId::proportional(12.2);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_id.clone(), Color32::WHITE);
    let icon_sz = 13.5;
    let w = (galley.size().x + icon_sz + 24.0).max(min_size.x);
    let h = min_size.y.max(25.0);

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let hover_t = ui
        .ctx()
        .animate_bool_with_time(ui.scope_id().with(id_salt).with("phov"), resp.hovered(), 0.16);
    let lighter = lerp_color(accent, Color32::WHITE, 0.14);
    let bg = lerp_color(accent, lighter, hover_t);

    if ui.is_rect_visible(rect) {
        if hover_t > 0.05 {
            ui.painter().rect_filled(
                rect.expand(1.5),
                CornerRadius::same(8),
                accent.gamma_multiply(0.22 * hover_t),
            );
        }
        ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
        let content_w = icon_sz + 6.0 + galley.size().x;
        let start_x = rect.center().x - content_w * 0.5;
        let icon_rect = Rect::from_center_size(
            Pos2::new(start_x + icon_sz * 0.5, rect.center().y),
            Vec2::splat(icon_sz),
        );
        paint_icon(ui.painter(), icon_rect, icon, Color32::WHITE);
        let tpos = Pos2::new(icon_rect.max.x + 6.0, rect.center().y - galley.size().y * 0.5);
        ui.painter().galley(tpos, galley, Color32::WHITE);
    }
    resp
}

/// Elevated Welcome-screen action tile with crisp vector icon, subtitle, and smooth animated hover border.
pub fn welcome_action_tile(
    ui: &mut Ui,
    id_salt: &str,
    icon: Icon,
    title: &str,
    subtitle: &str,
    primary: bool,
    accent: Color32,
    card_bg: Color32,
    border_col: Color32,
) -> Response {
    let size = Vec2::new(140.0, 74.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(ui.scope_id().with(id_salt).with("tile"), resp.hovered(), 0.18);

    let bg = if primary {
        lerp_color(accent, lerp_color(accent, Color32::WHITE, 0.13), hover_t)
    } else {
        lerp_color(card_bg, accent.gamma_multiply(0.14), hover_t)
    };
    let stroke = if primary {
        Stroke::new(1.0, lerp_color(accent, Color32::WHITE.gamma_multiply(0.35), hover_t))
    } else {
        Stroke::new(1.0, lerp_color(border_col, accent.gamma_multiply(0.85), hover_t))
    };

    if ui.is_rect_visible(rect) {
        if primary && hover_t > 0.05 {
            ui.painter().rect_filled(
                rect.expand(2.0),
                CornerRadius::same(12),
                accent.gamma_multiply(0.20 * hover_t),
            );
        }
        ui.painter()
            .rect(rect, CornerRadius::same(11), bg, stroke, StrokeKind::Inside);

        let icon_bg = if primary {
            Color32::from_white_alpha(38)
        } else {
            accent.gamma_multiply(0.18)
        };
        let badge = Rect::from_min_size(
            Pos2::new(rect.min.x + 12.0, rect.min.y + 11.0),
            Vec2::splat(26.0),
        );
        ui.painter().rect_filled(badge, CornerRadius::same(7), icon_bg);
        paint_icon(
            ui.painter(),
            badge.shrink(5.0),
            icon,
            if primary { Color32::WHITE } else { accent },
        );

        let title_col = if primary {
            Color32::WHITE
        } else {
            ui.visuals().text_color()
        };
        let sub_col = if primary {
            Color32::from_white_alpha(205)
        } else {
            ui.visuals().weak_text_color()
        };
        let tg = ui.painter().layout_no_wrap(
            title.to_string(),
            egui::FontId::proportional(12.4),
            title_col,
        );
        ui.painter()
            .galley(Pos2::new(rect.min.x + 12.0, rect.min.y + 42.0), tg, title_col);

        let sg = ui.painter().layout_no_wrap(
            subtitle.to_string(),
            egui::FontId::proportional(10.0),
            sub_col,
        );
        ui.painter()
            .galley(Pos2::new(rect.min.x + 12.0, rect.min.y + 57.0), sg, sub_col);
    }

    resp
}

/// Helper for small quick-action buttons with crisp icon + text inside floating popups (like the text selection bar).
pub fn quick_bar_btn(
    ui: &mut Ui,
    id_salt: &str,
    icon: Icon,
    label: &str,
    primary: bool,
    accent: Color32,
) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(11.4),
        Color32::WHITE,
    );
    let icon_sz = 12.0;
    let w = 14.0 + icon_sz + 4.5 + galley.size().x;
    let h = 24.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(ui.scope_id().with(id_salt).with("qhov"), resp.hovered(), 0.14);

    let bg = if primary {
        lerp_color(accent, lerp_color(accent, Color32::WHITE, 0.16), hover_t)
    } else {
        let hv = if ui.visuals().dark_mode {
            Color32::from_white_alpha(22)
        } else {
            Color32::from_black_alpha(16)
        };
        lerp_color(Color32::TRANSPARENT, hv, hover_t)
    };
    let fg = if primary {
        Color32::WHITE
    } else {
        lerp_color(ui.visuals().text_color(), accent, hover_t * 0.45)
    };

    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.min.x + 7.0 + icon_sz * 0.5, rect.center().y),
            Vec2::splat(icon_sz),
        );
        paint_icon(ui.painter(), icon_rect, icon, fg);
        let tg = ui.painter().layout_no_wrap(
            label.to_string(),
            egui::FontId::proportional(11.4),
            fg,
        );
        ui.painter().galley(
            Pos2::new(icon_rect.max.x + 4.5, rect.center().y - tg.size().y * 0.5),
            tg,
            fg,
        );
    }
    resp
}

/// Compact animated square vector-icon button (for `<`, `>`, `-`, `+`, `×`).
pub fn mini_icon_btn(
    ui: &mut Ui,
    id_salt: &str,
    icon: Icon,
    enabled: bool,
    accent: Color32,
) -> Response {
    let size = Vec2::new(25.0, 25.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let hover_t = ui.ctx().animate_bool_with_time(
        ui.scope_id().with(id_salt).with("mhov"),
        enabled && resp.hovered(),
        0.14,
    );
    let idle_bg = ui.visuals().widgets.inactive.bg_fill.gamma_multiply(0.75);
    let hover_bg = lerp_color(idle_bg, accent.gamma_multiply(0.28), hover_t);
    let fg = if !enabled {
        ui.visuals().weak_text_color().gamma_multiply(0.45)
    } else {
        lerp_color(ui.visuals().text_color(), accent, hover_t * 0.7)
    };
    if ui.is_rect_visible(rect) {
        let stroke = if hover_t > 0.05 {
            Stroke::new(1.0, accent.gamma_multiply(0.55 * hover_t))
        } else {
            Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color.gamma_multiply(0.5))
        };
        ui.painter()
            .rect(rect, CornerRadius::same(6), hover_bg, stroke, StrokeKind::Inside);
        paint_icon(ui.painter(), rect.shrink(5.5), icon, fg);
    }
    resp
}

#[allow(dead_code)]
pub fn badge_pill(ui: &mut Ui, text: &str, col: Color32) {
    let f = egui::Frame::new()
        .fill(col.gamma_multiply(0.16))
        .stroke(Stroke::new(1.0, col.gamma_multiply(0.5)))
        .corner_radius(CornerRadius::same(99))
        .inner_margin(egui::Margin::symmetric(8, 2));
    f.show(ui, |ui| {
        ui.label(RichText::new(text).size(10.5).strong().color(col));
    });
}
