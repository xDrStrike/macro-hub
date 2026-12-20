use eframe::egui::{self, Color32, CornerRadius, Stroke};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

pub const BG: Color32 = Color32::from_rgb(0x0b, 0x0b, 0x0c);
pub const SURFACE: Color32 = Color32::from_rgb(0x0e, 0x0e, 0x10);
pub const RAISED: Color32 = Color32::from_rgb(0x15, 0x15, 0x17);
pub const LINE: Color32 = Color32::from_rgb(0x23, 0x23, 0x27);
pub const LINE_SOFT: Color32 = Color32::from_rgb(0x1a, 0x1a, 0x1d);
pub const FIELD_LINE: Color32 = Color32::from_rgb(0x2c, 0x2c, 0x31);
pub const TEXT: Color32 = Color32::from_rgb(0xe4, 0xe4, 0xe7);
pub const MUTED: Color32 = Color32::from_rgb(0x8b, 0x8b, 0x94);
pub const WARN: Color32 = Color32::from_rgb(0xf5, 0xc4, 0x51);

pub const DEFAULT_ACCENT: &str = "#3ccfff";
pub const PRESETS: [(&str, &str); 6] = [
    ("Cyan", "#3ccfff"),
    ("Grün", "#5bd98a"),
    ("Violett", "#a78bfa"),
    ("Orange", "#ff9f43"),
    ("Rot", "#ff5c6c"),
    ("Weiß", "#e4e4e7"),
];

#[derive(Serialize, Deserialize, Clone)]
pub struct UiConfig {
    pub accent: String,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self { accent: DEFAULT_ACCENT.into() }
    }
}

fn path() -> PathBuf {
    g915d::config::config_path().with_file_name("ui.toml")
}

impl UiConfig {
    pub fn load() -> Self {
        fs::read_to_string(path()).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) -> Result<(), String> {
        let p = path();
        fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&p, toml::to_string_pretty(self).map_err(|e| e.to_string())?)
            .map_err(|e| format!("{}: {e}", p.display()))
    }
    pub fn color(&self) -> Color32 {
        parse_hex(&self.accent).unwrap_or_else(|| parse_hex(DEFAULT_ACCENT).unwrap())
    }
}

pub fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// Lesbare Schriftfarbe auf einer Akzentfläche.
pub fn on_accent(c: Color32) -> Color32 {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let lum = 0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b());
    if lum > 0.35 { Color32::from_rgb(0x04, 0x14, 0x1a) } else { Color32::WHITE }
}

/// Akzent 32 % auf BG gemischt (für feine Umrandungen).
pub fn accent_line(c: Color32) -> Color32 {
    let m = |a: u8, b: u8| (a as f32 * 0.32 + b as f32 * 0.68) as u8;
    Color32::from_rgb(m(c.r(), BG.r()), m(c.g(), BG.g()), m(c.b(), BG.b()))
}

pub fn apply(ctx: &egui::Context, accent: Color32) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = SURFACE;
    v.extreme_bg_color = BG;
    v.faint_bg_color = SURFACE;
    v.hyperlink_color = accent;
    v.selection.bg_fill = accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, accent);
    let r = CornerRadius::same(3);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.corner_radius = r;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = r;
        w.fg_stroke = Stroke::new(1.0, TEXT);
    }
    v.widgets.inactive.bg_fill = BG;
    v.widgets.inactive.weak_bg_fill = BG;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, FIELD_LINE);
    v.widgets.hovered.bg_fill = RAISED;
    v.widgets.hovered.weak_bg_fill = RAISED;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, MUTED);
    v.widgets.active.bg_fill = RAISED;
    v.widgets.active.weak_bg_fill = RAISED;
    v.widgets.active.bg_stroke = Stroke::new(1.0, accent);
    v.widgets.open.bg_fill = RAISED;
    v.widgets.open.weak_bg_fill = RAISED;
    ctx.set_visuals(v);
}
