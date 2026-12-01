use std::fs;
use std::path::PathBuf;

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, TextStyle};

pub const BG: Color32 = Color32::from_rgb(10, 14, 20);
pub const SIDEBAR: Color32 = Color32::from_rgb(15, 21, 30);
pub const CARD: Color32 = Color32::from_rgb(20, 28, 39);
pub const CARD_ALT: Color32 = Color32::from_rgb(25, 34, 47);
pub const CARD_HOVER: Color32 = Color32::from_rgb(31, 42, 58);
pub const INPUT: Color32 = Color32::from_rgb(12, 18, 26);
pub const BORDER: Color32 = Color32::from_rgb(38, 50, 66);
pub const BORDER_SOFT: Color32 = Color32::from_rgb(29, 40, 54);
pub const TEXT: Color32 = Color32::from_rgb(232, 239, 248);
pub const TEXT_SOFT: Color32 = Color32::from_rgb(184, 197, 213);
pub const MUTED: Color32 = Color32::from_rgb(126, 143, 162);
pub const ACCENT: Color32 = Color32::from_rgb(247, 159, 39);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(255, 179, 74);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(74, 52, 25);
pub const SUCCESS: Color32 = Color32::from_rgb(73, 201, 147);
pub const SUCCESS_DARK: Color32 = Color32::from_rgb(23, 61, 48);
pub const DANGER: Color32 = Color32::from_rgb(242, 106, 106);
pub const DANGER_DARK: Color32 = Color32::from_rgb(67, 32, 38);
pub const INFO: Color32 = Color32::from_rgb(101, 164, 244);
pub const CONSOLE_BG: Color32 = Color32::from_rgb(7, 11, 16);

pub fn configure_theme(context: &egui::Context) {
    install_cjk_font(context);

    let mut style = (*context.style()).clone();
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(25.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(12.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(13.0, FontFamily::Monospace),
    );
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.interact_size.y = 34.0;

    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = BG;
    visuals.window_fill = CARD;
    visuals.extreme_bg_color = INPUT;
    visuals.faint_bg_color = CARD_ALT;
    visuals.selection.bg_fill = ACCENT_DARK;
    visuals.selection.stroke = egui::Stroke::new(1.0, ACCENT);
    visuals.hyperlink_color = INFO;
    visuals.window_stroke = egui::Stroke::new(1.0, BORDER);

    visuals.widgets.noninteractive.bg_fill = CARD;
    visuals.widgets.noninteractive.weak_bg_fill = CARD;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER_SOFT);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, TEXT_SOFT);

    visuals.widgets.inactive.bg_fill = CARD_ALT;
    visuals.widgets.inactive.weak_bg_fill = CARD_ALT;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, BORDER_SOFT);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, TEXT_SOFT);

    visuals.widgets.hovered.bg_fill = CARD_HOVER;
    visuals.widgets.hovered.weak_bg_fill = CARD_HOVER;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, BORDER);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, TEXT);

    visuals.widgets.active.bg_fill = ACCENT_DARK;
    visuals.widgets.active.weak_bg_fill = ACCENT_DARK;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, ACCENT_HOVER);

    visuals.widgets.open.bg_fill = CARD_HOVER;
    visuals.widgets.open.weak_bg_fill = CARD_HOVER;
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0, ACCENT);

    style.visuals = visuals;
    context.set_style(style);
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .stroke(egui::Stroke::new(1.0, BORDER_SOFT))
        .corner_radius(10)
        .inner_margin(egui::Margin::same(16))
}

pub fn muted_card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD_ALT)
        .stroke(egui::Stroke::new(1.0, BORDER_SOFT))
        .corner_radius(8)
        .inner_margin(egui::Margin::same(12))
}

pub fn primary_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(text.into())
            .color(Color32::from_rgb(25, 18, 7))
            .strong(),
    )
    .fill(ACCENT)
    .stroke(egui::Stroke::NONE)
    .corner_radius(7)
}

pub fn secondary_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.into()).color(TEXT_SOFT))
        .fill(CARD_ALT)
        .stroke(egui::Stroke::new(1.0, BORDER))
        .corner_radius(7)
}

pub fn danger_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.into()).color(DANGER))
        .fill(DANGER_DARK)
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(101, 49, 56)))
        .corner_radius(7)
}

pub fn app_icon() -> egui::IconData {
    const FINAL_SIZE: usize = 64;
    const SCALE: usize = 4;
    const SIZE: usize = FINAL_SIZE * SCALE;
    let mut high = vec![0u8; SIZE * SIZE * 4];

    let background = (22, 30, 42);
    let border = (247, 159, 39);
    let foreground = (238, 244, 251);
    let accent = (247, 159, 39);

    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let inside = rounded_rect_sdf(px, py, 8.0, 8.0, SIZE as f32 - 8.0, SIZE as f32 - 8.0, 48.0) <= 0.0;
            if !inside {
                continue;
            }

            let distance = rounded_rect_sdf(px, py, 8.0, 8.0, SIZE as f32 - 8.0, SIZE as f32 - 8.0, 48.0).abs();
            let mut color = if distance < 9.0 { border } else { background };

            let u_left = 98.0;
            let u_right = 154.0;
            let u_top = 84.0;
            let u_bottom = 158.0;
            let stroke = 9.0;
            let on_u = ((px - u_left).abs() < stroke && (u_top..=u_bottom).contains(&py))
                || ((px - u_right).abs() < stroke && (u_top..=u_bottom).contains(&py))
                || circle_ring(px, py, (u_left + u_right) / 2.0, u_bottom, 28.0, stroke);
            if on_u {
                color = foreground;
            }

            let v_on = distance_to_segment(px, py, 166.0, 84.0, 196.0, 174.0) < stroke
                || distance_to_segment(px, py, 196.0, 174.0, 226.0, 84.0) < stroke;
            if v_on {
                color = accent;
            }

            let index = (y * SIZE + x) * 4;
            high[index] = color.0;
            high[index + 1] = color.1;
            high[index + 2] = color.2;
            high[index + 3] = 255;
        }
    }

    let mut rgba = Vec::with_capacity(FINAL_SIZE * FINAL_SIZE * 4);
    for y in 0..FINAL_SIZE {
        for x in 0..FINAL_SIZE {
            let mut sums = [0u32; 4];
            for sy in 0..SCALE {
                for sx in 0..SCALE {
                    let index = ((y * SCALE + sy) * SIZE + (x * SCALE + sx)) * 4;
                    for channel in 0..4 {
                        sums[channel] += high[index + channel] as u32;
                    }
                }
            }
            for sum in sums {
                rgba.push((sum / (SCALE * SCALE) as u32) as u8);
            }
        }
    }

    egui::IconData {
        rgba,
        width: FINAL_SIZE as u32,
        height: FINAL_SIZE as u32,
    }
}

fn rounded_rect_sdf(x: f32, y: f32, left: f32, top: f32, right: f32, bottom: f32, radius: f32) -> f32 {
    let center_x = (left + right) * 0.5;
    let center_y = (top + bottom) * 0.5;
    let half_width = (right - left) * 0.5 - radius;
    let half_height = (bottom - top) * 0.5 - radius;
    let dx = (x - center_x).abs() - half_width;
    let dy = (y - center_y).abs() - half_height;
    let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    outside + dx.max(dy).min(0.0) - radius
}

fn circle_ring(x: f32, y: f32, center_x: f32, center_y: f32, radius: f32, width: f32) -> bool {
    let distance = ((x - center_x).powi(2) + (y - center_y).powi(2)).sqrt();
    distance <= radius && distance >= radius - width * 2.0 && y >= center_y
}

fn distance_to_segment(x: f32, y: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let apx = x - ax;
    let apy = y - ay;
    let length_squared = abx * abx + aby * aby;
    let t = if length_squared == 0.0 {
        0.0
    } else {
        ((apx * abx + apy * aby) / length_squared).clamp(0.0, 1.0)
    };
    let closest_x = ax + abx * t;
    let closest_y = ay + aby * t;
    ((x - closest_x).powi(2) + (y - closest_y).powi(2)).sqrt()
}

fn install_cjk_font(context: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = font_candidates();

    for path in candidates {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let name = "uvv-cjk".to_owned();
        fonts
            .font_data
            .insert(name.clone(), FontData::from_owned(bytes).into());
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.push(name.clone());
        }
        if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
            family.push(name);
        }
        break;
    }

    context.set_fonts(fonts);
}

fn font_candidates() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let windir = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let fonts = windir.join("Fonts");
        vec![
            fonts.join("Deng.ttf"),
            fonts.join("msyh.ttc"),
            fonts.join("msyhbd.ttc"),
            fonts.join("simhei.ttf"),
            fonts.join("simsun.ttc"),
        ]
    }

    #[cfg(target_os = "macos")]
    {
        vec![
            PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
            PathBuf::from("/System/Library/Fonts/STHeiti Medium.ttc"),
        ]
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        vec![
            PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
            PathBuf::from("/usr/share/fonts/truetype/wqy/wqy-microhei.ttc"),
            PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
        ]
    }
}
